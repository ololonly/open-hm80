//! Updates from the GitHub releases: checked in the background shortly after start and then every few hours (unless
//! the user turned that off), and from the tray menu and the window's Details. An update is only installed after
//! the user presses "Install and restart" in the window.
//!
//! The state lives here and reaches the window as the `update` event and `get_update`, so a window created later
//! still sees an offer found while it was closed. Nothing here opens the window or a dialog by itself.
//!
//! Every check and install runs on one thread, so they never overlap. A failed background check says nothing; the
//! app keeps running and syncing whatever goes wrong before the installer starts.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::async_runtime::block_on;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Updater, UpdaterExt};

use crate::monitor::lock;
use crate::{store, tray};

const FIRST_CHECK: Duration = Duration::from_secs(30);
const PERIOD: Duration = Duration::from_hours(6);
// Only the check: the download after "Install" has none, an installer can take a while on a slow link.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// Download progress reaches the window at most about ten times a second.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// Where checking or installing stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate {
        version: String,
    },
    Available {
        version: String,
    },
    /// Bytes received so far, and the length if the server sent one.
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    /// Downloaded and verified; the installer starts and the app exits.
    Installing {
        version: String,
    },
    Failed {
        error: String,
    },
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    status: Status,
    /// Whether the strip under the header shows the status: the "install?" question, or the answer to a tray check.
    offer: bool,
    /// Whether to check in the background.
    auto: bool,
}

#[derive(Debug, Default)]
struct State {
    status: Status,
    offer: bool,
    /// The version the user last answered "Later" to.
    declined: Option<String>,
    auto: bool,
}

impl State {
    /// A check found `version`.
    fn found(&mut self, version: String, manual: bool) {
        self.offer = should_prompt(self.declined.as_deref(), &version, manual);
        self.status = Status::Available { version };
    }

    /// "Later": hide the question and do not ask again for this version until the user checks by hand.
    fn later(&mut self) {
        if let Status::Available { version } = &self.status {
            self.declined = Some(version.clone());
        }
        self.offer = false;
    }

    fn view(&self) -> UpdateView {
        UpdateView { status: self.status.clone(), offer: self.offer, auto: self.auto }
    }
}

/// The tray's update item: it leads to a found update, else checks.
fn tray_text(status: &Status) -> String {
    match status {
        Status::Available { version } => format!("Update to {version}…"),
        _ => "Check for updates…".into(),
    }
}

enum Request {
    /// `show`: put the answer in the strip, for a check the window's Details did not start.
    Check {
        show: bool,
    },
    Install,
}

struct Shared {
    requests: Sender<Request>,
    state: Mutex<State>,
    dir: PathBuf,
}

/// Start the thread that checks for updates; `dir` holds the settings file.
pub fn start(app: &AppHandle, dir: PathBuf) -> std::io::Result<()> {
    let (requests, received) = mpsc::channel();
    let state = State { auto: store::load_auto_update(&dir), ..State::default() };
    app.manage(Shared { requests, state: Mutex::new(state), dir });
    let app = app.clone();
    thread::Builder::new().name("updater".into()).spawn(move || {
        let mut wait = FIRST_CHECK;
        loop {
            let request = match received.recv_timeout(wait) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            wait = PERIOD;
            match request {
                Some(Request::Check { show }) => check(&app, true, show),
                Some(Request::Install) => install(&app),
                None if with_state(&app, |s| s.auto) => check(&app, false, false),
                None => {}
            }
        }
    })?;
    Ok(())
}

/// The current state, for a window that just opened.
pub fn view(app: &AppHandle) -> UpdateView {
    with_state(app, |s| s.view())
}

/// Check now, because the user asked to in Details, which shows the answer.
pub fn check_now(app: &AppHandle) {
    let _ = app.state::<Shared>().requests.send(Request::Check { show: false });
}

/// Install the update the window offers, because the user pressed the button.
pub fn install_now(app: &AppHandle) {
    let _ = app.state::<Shared>().requests.send(Request::Install);
}

/// "Later".
pub fn later(app: &AppHandle) {
    change(app, State::later);
}

/// The tray's update item: show the found update in the window again, or check. The tray opens the window.
pub fn from_tray(app: &AppHandle) {
    let found = with_state(app, |s| matches!(s.status, Status::Available { .. }));
    if found {
        change(app, |s| s.offer = true);
    } else {
        let _ = app.state::<Shared>().requests.send(Request::Check { show: true });
    }
}

/// Turn background checks on or off, and remember it.
pub fn set_auto(app: &AppHandle, on: bool) -> Result<(), String> {
    store::save_auto_update(&app.state::<Shared>().dir, on).map_err(|e| format!("Could not save the setting: {e}"))?;
    change(app, |s| s.auto = on);
    Ok(())
}

fn with_state<T>(app: &AppHandle, f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut app.state::<Shared>().state.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Change the state, then tell the window and the tray.
fn change(app: &AppHandle, f: impl FnOnce(&mut State)) {
    let (before, view) = with_state(app, |s| {
        let before = tray_text(&s.status);
        f(s);
        (before, s.view())
    });
    let text = tray_text(&view.status);
    if text != before {
        tray::set_update_text(app, text);
    }
    let _ = app.emit("update", view);
}

fn set_status(app: &AppHandle, status: Status) {
    change(app, |s| s.status = status);
}

fn updater(app: &AppHandle) -> tauri_plugin_updater::Result<Updater> {
    let window_open = app.get_webview_window(tray::WINDOW).is_some();
    app.updater_builder()
        .timeout(CHECK_TIMEOUT)
        // The plugin would restart the app with its original arguments; relaunch_args decides instead.
        .restart_after_install(false)
        .installer_args(relaunch_args(window_open))
        .build()
}

fn check(app: &AppHandle, manual: bool, show: bool) {
    if cfg!(debug_assertions) {
        if manual {
            change(app, |s| {
                s.offer = show;
                s.status = Status::Failed { error: "Development builds do not update.".into() };
            });
        }
        return;
    }
    if manual {
        change(app, |s| {
            s.offer = show;
            s.status = Status::Checking;
        });
    }
    match updater(app).and_then(|updater| block_on(updater.check())) {
        Ok(Some(update)) => change(app, |s| s.found(update.version, manual)),
        Ok(None) => {
            let version = app.package_info().version.to_string();
            change(app, |s| {
                s.offer = show;
                s.status = Status::UpToDate { version };
            });
        }
        Err(e) if manual => set_status(app, Status::Failed { error: format!("Could not check for updates: {e}") }),
        Err(_) => {}
    }
}

/// Why installing has to wait, in the words the window uses too.
fn refusal(app: &AppHandle) -> Option<&'static str> {
    let core = lock(app);
    if core.snapshot().pending_import.is_some() {
        Some("Confirm or discard the imported profile first.")
    } else if core.snapshot().calibrating {
        Some("Stop calibration first (Stop and save).")
    } else if core.screen_running() {
        Some("Wait for the screen upload to finish, or cancel it.")
    } else {
        None
    }
}

fn install(app: &AppHandle) {
    let Status::Available { version } = with_state(app, |s| s.status.clone()) else {
        return;
    };
    if let Some(reason) = refusal(app) {
        set_status(app, Status::Failed { error: reason.into() });
        return;
    }
    change(app, |s| {
        s.offer = true;
        s.status = Status::Downloading { version, received: 0, total: None };
    });
    // Checked again here, so the installer arguments follow whether the window is open now.
    let update = match updater(app).and_then(|updater| block_on(updater.check())) {
        Ok(Some(update)) => update,
        Ok(None) => {
            let version = app.package_info().version.to_string();
            return set_status(app, Status::UpToDate { version });
        }
        Err(e) => return set_status(app, Status::Failed { error: format!("The update failed: {e}") }),
    };
    let version = &update.version;
    let mut received = 0;
    let mut shown = Instant::now();
    let on_chunk = |chunk: usize, total: Option<u64>| {
        received += chunk as u64;
        if shown.elapsed() >= PROGRESS_EVERY {
            shown = Instant::now();
            set_status(app, Status::Downloading { version: version.clone(), received, total });
        }
    };
    let on_downloaded = || set_status(app, Status::Installing { version: version.clone() });
    // Returns only on failure: the plugin verifies the signature, starts the installer and exits the process.
    if let Err(e) = block_on(update.download_and_install(on_chunk, on_downloaded)) {
        set_status(app, Status::Failed { error: format!("The update failed: {e}") });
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
    fn an_offer_waits_for_the_window_and_later_hides_it() {
        let mut state = State::default();
        state.found("0.9.0".into(), false);
        assert!(state.offer, "a background find is offered");
        assert_eq!(tray_text(&state.status), "Update to 0.9.0…");

        state.later();
        assert!(!state.offer);
        assert_eq!(state.status, Status::Available { version: "0.9.0".into() }, "Details still shows it");
        state.found("0.9.0".into(), false);
        assert!(!state.offer, "the next background check does not ask again");
        state.found("0.9.0".into(), true);
        assert!(state.offer, "a check by hand does");
        state.later();
        state.found("0.10.0".into(), false);
        assert!(state.offer, "a newer version is offered");

        state.status = Status::Checking;
        assert_eq!(tray_text(&state.status), "Check for updates…");
    }

    #[test]
    fn the_window_reads_kebab_case_kinds() {
        let view = State { status: Status::UpToDate { version: "0.8.0".into() }, ..State::default() }.view();
        let json = serde_json::to_value(view).expect("serializes");
        assert_eq!(json["status"], serde_json::json!({ "kind": "up-to-date", "version": "0.8.0" }));
        assert_eq!((json["offer"].clone(), json["auto"].clone()), (false.into(), false.into()));
    }

    #[test]
    fn relaunch_opens_the_window_only_if_it_was_open() {
        assert_eq!(relaunch_args(true), ["/R"]);
        assert_eq!(relaunch_args(false), ["/R", "/ARGS", "--autostart"]);
    }
}
