//! The tray icon, the one window, and when the app opens that window by itself.
//!
//! The app lives in the tray. The window is created on demand and destroyed when closed, so no `WebView2` runs
//! while nobody looks at it; the core keeps syncing either way.

use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::snapshot::{Phase, Snapshot};
use crate::sync::Attention;

/// The argument the autostart entry launches the app with: start in the tray, without a window.
pub const AUTOSTART_ARG: &str = "--autostart";

pub const WINDOW: &str = "main";
const TRAY: &str = "main";

/// What the tray last showed and the last attention the user was told about.
struct Shown {
    tooltip: &'static str,
    attention: Option<Attention>,
}

/// Serializes window creation: the label check and the window's registration are not atomic in Tauri.
static OPENING: Mutex<()> = Mutex::new(());

/// Focus the window, or create it from `tauri.conf.json` if there is none. Returns at once: creating waits for
/// the main thread, so it runs on a thread of its own. Tauri documents that building a window inside an event
/// handler deadlocks on Windows, and the core thread must not wait while it holds the core.
pub fn open_window(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let _opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = focus_or_create(&app);
    });
}

fn focus_or_create(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    // Built here, not from the config alone, so that release builds can switch the browser shortcuts (F5,
    // Ctrl+R/F/P, ...) off while dev builds keep them and the devtools.
    let config = app.config().app.windows[0].clone();
    // Hidden until the page has loaded: a window created on every tray click must not show a blank frame first.
    WebviewWindowBuilder::from_config(app, &config)?
        .browser_accelerator_keys(cfg!(debug_assertions))
        .visible(false)
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = window.show();
                let _ = window.set_focus();
            }
        })
        .build()?;
    Ok(())
}

/// The tray menu's update item, renamed when an update is found.
struct UpdateItem(MenuItem<tauri::Wry>);

/// Put the icon in the tray with its menu: Open, Start with Windows, the updates section, Quit.
pub fn create(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let tooltip = tooltip(Phase::default(), None);
    app.manage(Mutex::new(Shown { tooltip, attention: None }));
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Start with Windows",
        true,
        autolaunch().and_then(|a| a.is_enabled()).unwrap_or(false),
        None::<&str>,
    )?;
    let update = MenuItem::with_id(app, "update", "Check for updates…", true, None::<&str>)?;
    let auto_update =
        CheckMenuItem::with_id(app, "auto-update", "Automatic updates", true, crate::update::auto(app), None::<&str>)?;
    app.manage(UpdateItem(update.clone()));
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open", true, None::<&str>)?,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &update,
            &auto_update,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
        ],
    )?;
    TrayIconBuilder::with_id(TRAY)
        .icon(app.default_window_icon().ok_or("the app has no icon")?.clone())
        .tooltip(tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open_window(tray.app_handle());
            }
        })
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => open_window(app),
            "autostart" => toggle_autostart(app, &autostart),
            // The answer, or the found update, is shown in the window.
            "update" => {
                crate::update::from_tray(app);
                open_window(app);
            }
            // The click already flipped the check mark; undo it if the setting could not be saved.
            "auto-update" => {
                let on = auto_update.is_checked().unwrap_or(true);
                if let Err(e) = crate::update::set_auto(app, on) {
                    let _ = auto_update.set_checked(!on);
                    app.dialog().message(e).kind(MessageDialogKind::Error).show(|_| {});
                }
            }
            "quit" => quit(app),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Exit, after giving the core thread a short, bounded chance to stop a calibration run and cancel a screen upload.
/// Off the main thread, which must stay free while waiting.
fn quit(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        crate::stop_runs_within(&app, Duration::from_secs(1));
        app.exit(0);
    });
}

/// The autostart entry, always in the current user's hive (HKCU) even when the app runs elevated.
fn autolaunch() -> auto_launch::Result<AutoLaunch> {
    let exe = std::env::current_exe().map_err(auto_launch::Error::from)?;
    AutoLaunchBuilder::new()
        .set_app_name("open-hm80")
        .set_app_path(&exe.to_string_lossy())
        .set_args(&[AUTOSTART_ARG])
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .build()
}

fn toggle_autostart(app: &AppHandle, item: &CheckMenuItem<tauri::Wry>) {
    let result = autolaunch().and_then(|a| if a.is_enabled()? { a.disable() } else { a.enable() });
    // The click already flipped the check mark; show what is registered now, or undo the flip.
    match autolaunch().and_then(|a| a.is_enabled()) {
        Ok(on) => drop(item.set_checked(on)),
        Err(_) => drop(item.is_checked().and_then(|checked| item.set_checked(!checked))),
    }
    if let Err(e) = result {
        app.dialog()
            .message(format!("Could not change Start with Windows: {e}"))
            .kind(MessageDialogKind::Error)
            .show(|_| {});
    }
}

/// Rename the tray's update item. On the main thread, without waiting: the caller may hold a lock a command needs.
pub fn set_update_text(app: &AppHandle, text: String) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = handle.state::<UpdateItem>().0.set_text(text);
    });
}

/// Follow a published snapshot: update the tooltip if its text changed, and open the window if a new reason
/// needs the user and no window is open. Called with the core locked, so nothing here waits for the main thread.
pub fn follow(app: &AppHandle, snapshot: &Snapshot) {
    let mut shown = app.state::<Mutex<Shown>>().inner().lock().unwrap_or_else(PoisonError::into_inner);
    let text = tooltip(snapshot.phase, snapshot.attention);
    if text != shown.tooltip {
        shown.tooltip = text;
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(tray) = handle.tray_by_id(TRAY) {
                let _ = tray.set_tooltip(Some(text));
            }
        });
    }
    if needs_window(&mut shown.attention, snapshot.phase, snapshot.attention)
        && app.get_webview_window(WINDOW).is_none()
    {
        open_window(app);
    }
}

/// The tray tooltip for a connection state.
fn tooltip(phase: Phase, attention: Option<Attention>) -> &'static str {
    match (phase, attention) {
        (Phase::Disconnected, _) => "HM80: keyboard not connected",
        (Phase::Busy, _) => "HM80: port busy, close HM Driver",
        (Phase::Active, _) => "HM80: syncing",
        (Phase::Listening, None) => "HM80: listening",
        (Phase::Listening, Some(Attention::BrokenFirmware)) => "HM80: broken firmware, listening only",
        (Phase::Listening, Some(Attention::Halted)) => "HM80: halted, listening only",
        (Phase::Listening, Some(_)) => "HM80: needs attention",
    }
}

/// Whether a decision the user has to make is new, so the window should open. `last` is the last such reason
/// the user was told about. It survives replugs and reasons that need no decision, so closing the window keeps it
/// closed while the reason is unchanged; syncing clears it.
fn needs_window(last: &mut Option<Attention>, phase: Phase, attention: Option<Attention>) -> bool {
    match attention {
        Some(Attention::BrokenFirmware | Attention::Halted) => false,
        Some(
            reason @ (Attention::NotPaired
            | Attention::FirmwareChanged { .. }
            | Attention::ProfileMissing
            | Attention::ProfileCorrupt
            | Attention::ProfileChanged),
        ) => last.replace(reason) != Some(reason),
        None => {
            if phase == Phase::Active {
                *last = None;
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_texts() {
        assert_eq!(tooltip(Phase::Disconnected, None), "HM80: keyboard not connected");
        assert_eq!(tooltip(Phase::Busy, None), "HM80: port busy, close HM Driver");
        assert_eq!(tooltip(Phase::Active, None), "HM80: syncing");
        assert_eq!(tooltip(Phase::Listening, None), "HM80: listening");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::NotPaired)), "HM80: needs attention");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::ProfileCorrupt)), "HM80: needs attention");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::Halted)), "HM80: halted, listening only");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::BrokenFirmware)), "HM80: broken firmware, listening only");
    }

    #[test]
    fn a_new_decision_opens_the_window_once() {
        let mut last = None;
        let listen = |attention| (Phase::Listening, Some(attention));
        let mut step = |(phase, attention): (Phase, Option<Attention>)| needs_window(&mut last, phase, attention);

        assert!(step(listen(Attention::NotPaired)));
        assert!(!step(listen(Attention::NotPaired)), "not again every turn");
        // A replug: offline, then a few heartbeats with no verdict yet, then the same reason.
        assert!(!step((Phase::Disconnected, None)));
        assert!(!step((Phase::Listening, None)));
        assert!(!step(listen(Attention::NotPaired)), "not again for the same reason");
        // Reasons that need no decision change nothing.
        assert!(!step(listen(Attention::Halted)));
        assert!(!step(listen(Attention::BrokenFirmware)));
        assert!(!step(listen(Attention::NotPaired)));
        // Another reason opens it; once syncing, the same reason later opens it again.
        assert!(step(listen(Attention::ProfileMissing)));
        assert!(!step((Phase::Active, None)));
        assert!(step(listen(Attention::ProfileMissing)));
        let changed = Attention::FirmwareChanged { paired: [2, 5, 7], current: [2, 5, 9] };
        assert!(step(listen(changed)));
        assert!(!step(listen(changed)));
        assert!(step(listen(Attention::FirmwareChanged { paired: [2, 5, 7], current: [2, 5, 10] })));
    }
}
