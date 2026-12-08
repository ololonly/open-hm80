//! Updates from the GitHub releases: checked in the background shortly after start and then every few hours, and
//! from the tray menu. An update is only installed after the user agrees in a dialog.
//!
//! Every check runs on one thread, so two dialogs never overlap. A failed background check says nothing; the app
//! keeps running and syncing whatever goes wrong before the installer starts.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use tauri::async_runtime::block_on;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::monitor::lock;
use crate::tray;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const PERIOD: Duration = Duration::from_hours(6);
// Only the check: the download after "Install" has none, an installer can take a while on a slow link.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

/// Start the thread that checks for updates.
pub fn start(app: &AppHandle) -> std::io::Result<()> {
    let (requests, received) = mpsc::channel();
    app.manage(requests);
    let app = app.clone();
    thread::Builder::new().name("updater".into()).spawn(move || {
        let mut declined = None;
        let mut wait = FIRST_CHECK;
        loop {
            let manual = match received.recv_timeout(wait) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            wait = PERIOD;
            check(&app, manual, &mut declined);
        }
    })?;
    Ok(())
}

/// Check now, because the user asked to.
pub fn check_now(app: &AppHandle) {
    let _ = app.state::<Sender<()>>().send(());
}

/// `declined` is the version the user last answered "Later" to.
fn check(app: &AppHandle, manual: bool, declined: &mut Option<String>) {
    if cfg!(debug_assertions) {
        if manual {
            message(app, MessageDialogKind::Info, "Development builds do not update.");
        }
        return;
    }
    let window_open = app.get_webview_window(tray::WINDOW).is_some();
    let checked = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        // The plugin would restart the app with its original arguments; relaunch_args decides instead.
        .restart_after_install(false)
        .installer_args(relaunch_args(window_open))
        .build()
        .and_then(|updater| block_on(updater.check()));
    match checked {
        Ok(Some(update)) if should_prompt(declined.as_deref(), &update.version, manual) => {
            if ask(app, &update) {
                install(app, &update);
            } else {
                *declined = Some(update.version);
            }
        }
        Ok(None) if manual => {
            let version = &app.package_info().version;
            message(app, MessageDialogKind::Info, format!("You are up to date ({version})."));
        }
        Err(e) if manual => message(app, MessageDialogKind::Error, format!("Could not check for updates: {e}")),
        _ => {}
    }
}

/// Whether to offer `version`: always when the user asked, otherwise unless they already said "Later" to it.
fn should_prompt(declined: Option<&str>, version: &str, manual: bool) -> bool {
    manual || declined != Some(version)
}

/// Arguments for the NSIS installer in update mode: restart the app (`/R`), and without a window (`/ARGS
/// --autostart`) unless one was open.
fn relaunch_args(window_open: bool) -> &'static [&'static str] {
    if window_open {
        &["/R"]
    } else {
        &["/R", "/ARGS", tray::AUTOSTART_ARG]
    }
}

fn ask(app: &AppHandle, update: &Update) -> bool {
    app.dialog()
        .message(format!(
            "open-hm80 {} is available (this is {}).\n\nInstalling restarts the app. Syncing pauses for a few \
             seconds; the keyboard keeps working on the settings it stores.",
            update.version, update.current_version
        ))
        .title("Update available")
        .buttons(MessageDialogButtons::OkCancelCustom("Install".into(), "Later".into()))
        .blocking_show()
}

fn install(app: &AppHandle, update: &Update) {
    if lock(app).snapshot().pending_import.is_some() {
        let text = "Confirm or discard the imported profile first, then choose Check for updates in the tray menu.";
        message(app, MessageDialogKind::Warning, text);
        return;
    }
    if lock(app).snapshot().calibrating {
        let text = "Stop calibration first (Stop and save), then choose Check for updates in the tray menu.";
        message(app, MessageDialogKind::Warning, text);
        return;
    }
    if lock(app).screen_running() {
        let text =
            "Wait for the screen upload to finish (or cancel it), then choose Check for updates in the tray menu.";
        message(app, MessageDialogKind::Warning, text);
        return;
    }
    // Returns only on failure: the plugin verifies the signature, starts the installer and exits the process.
    if let Err(e) = block_on(update.download_and_install(|_, _| {}, || {})) {
        message(app, MessageDialogKind::Error, format!("The update failed: {e}"));
    }
}

fn message(app: &AppHandle, kind: MessageDialogKind, text: impl Into<String>) {
    app.dialog().message(text).title("open-hm80 update").kind(kind).blocking_show();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_holds_until_asked() {
        assert!(should_prompt(None, "0.3.0", false), "a new version is offered");
        assert!(!should_prompt(Some("0.3.0"), "0.3.0", false), "Later is not asked again");
        assert!(should_prompt(Some("0.3.0"), "0.3.0", true), "unless the user checks");
        assert!(should_prompt(Some("0.3.0"), "0.4.0", false), "a newer version is offered");
    }

    #[test]
    fn relaunch_opens_the_window_only_if_it_was_open() {
        assert_eq!(relaunch_args(true), ["/R"]);
        assert_eq!(relaunch_args(false), ["/R", "/ARGS", "--autostart"]);
    }
}
