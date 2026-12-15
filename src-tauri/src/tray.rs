//! The tray icon, the one window, and when the app opens that window by itself.
//!
//! The app lives in the tray. The window is created on demand and destroyed when closed, so no `WebView2` runs
//! while nobody looks at it; the core keeps syncing either way.

use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use hm80_core::FN_LAYER;
use tauri::image::Image;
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
    look: Look,
    status: String,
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

/// The tray menu's first item: a disabled line saying what the app does.
struct StatusItem(MenuItem<tauri::Wry>);

/// Put the icon in the tray with its menu: the status line, Open window, Start with Windows, the updates section,
/// Quit.
pub fn create(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let first = Snapshot::default();
    let tooltip = tooltip(first.phase, first.attention);
    let look = look(first.phase, first.attention);
    let line = status_line(&first);
    let status = MenuItem::with_id(app, "status", &line, false, None::<&str>)?;
    app.manage(StatusItem(status.clone()));
    app.manage(Mutex::new(Shown { tooltip, look, status: line, attention: None }));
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
            &status,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "open", "Open window", true, None::<&str>)?,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &update,
            &auto_update,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
        ],
    )?;
    TrayIconBuilder::with_id(TRAY)
        .icon(look.image())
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

/// Follow a published snapshot: update the tooltip, the icon and the menu's status line where they changed, and
/// open the window if a new reason needs the user and no window is open. Called with the core locked, so nothing
/// here waits for the main thread.
pub fn follow(app: &AppHandle, snapshot: &Snapshot) {
    let mut shown = app.state::<Mutex<Shown>>().inner().lock().unwrap_or_else(PoisonError::into_inner);
    let text = tooltip(snapshot.phase, snapshot.attention);
    let icon = look(snapshot.phase, snapshot.attention);
    if text != shown.tooltip || icon != shown.look {
        shown.tooltip = text;
        shown.look = icon;
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(tray) = handle.tray_by_id(TRAY) {
                let _ = tray.set_tooltip(Some(text));
                let _ = tray.set_icon(Some(icon.image()));
            }
        });
    }
    let status = status_line(snapshot);
    if status != shown.status {
        shown.status.clone_from(&status);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = handle.state::<StatusItem>().0.set_text(status);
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
        (Phase::Disconnected, _) => "open-hm80: keyboard not connected",
        (Phase::Busy, _) => "open-hm80: port busy, close HM Driver",
        (Phase::Active, _) => "open-hm80: syncing",
        (Phase::Listening, None) => "open-hm80: listening",
        (Phase::Listening, Some(Attention::BrokenFirmware)) => "open-hm80: broken firmware, listening only",
        (Phase::Listening, Some(Attention::Halted)) => "open-hm80: halted, listening only",
        (Phase::Listening, Some(_)) => "open-hm80: needs attention",
    }
}

/// The tray icon: the app icon with a badge for the kind of state, or greyed out with no keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Syncing,
    Listening,
    Attention,
    Stopped,
    Offline,
}

impl Look {
    fn image(self) -> Image<'static> {
        match self {
            Self::Syncing => tauri::include_image!("icons/tray/syncing.png"),
            Self::Listening => tauri::include_image!("icons/tray/listening.png"),
            Self::Attention => tauri::include_image!("icons/tray/attention.png"),
            Self::Stopped => tauri::include_image!("icons/tray/stopped.png"),
            Self::Offline => tauri::include_image!("icons/tray/offline.png"),
        }
    }
}

/// The tray icon for a connection state: a decision the user has to make is "attention", a state the app will
/// not leave by itself (port busy, halted, broken firmware) is "stopped".
fn look(phase: Phase, attention: Option<Attention>) -> Look {
    match (phase, attention) {
        (Phase::Disconnected, _) => Look::Offline,
        (Phase::Busy, _) | (Phase::Listening, Some(Attention::Halted | Attention::BrokenFirmware)) => Look::Stopped,
        (Phase::Active, _) => Look::Syncing,
        (Phase::Listening, None) => Look::Listening,
        (Phase::Listening, Some(_)) => Look::Attention,
    }
}

/// The tray menu's status line. Upload progress goes in steps of 5%, so the item is not renamed with every
/// snapshot.
fn status_line(snapshot: &Snapshot) -> String {
    let head = match (snapshot.phase, snapshot.attention) {
        (Phase::Disconnected, _) => return "Keyboard not connected".into(),
        (Phase::Busy, _) => return "Port busy · close HM Driver".into(),
        (Phase::Active, _) if snapshot.calibrating => return "Calibrating".into(),
        (Phase::Active, _) => match snapshot.screen_upload.as_ref().filter(|u| u.state.running()) {
            Some(u) => {
                return format!("Uploading {}%", (u.sent * 100).checked_div(u.total).unwrap_or(0).min(100) / 5 * 5)
            }
            None => "Syncing",
        },
        (Phase::Listening, None) => "Listening only",
        (Phase::Listening, Some(Attention::Halted)) => "Halted · listening only",
        (Phase::Listening, Some(Attention::BrokenFirmware)) => "Broken firmware · listening only",
        (Phase::Listening, Some(Attention::NotPaired)) => "Needs attention · not paired",
        (Phase::Listening, Some(Attention::FirmwareChanged { .. })) => "Needs attention · firmware changed",
        (Phase::Listening, Some(Attention::ProfileMissing)) => "Needs attention · no stored profile",
        (Phase::Listening, Some(Attention::ProfileCorrupt)) => "Needs attention · profile unreadable",
        (Phase::Listening, Some(Attention::ProfileChanged)) => "Needs attention · profile changed outside the app",
    };
    let layer = snapshot.active_layer.filter(|_| snapshot.phase == Phase::Active).map(|layer| {
        if usize::from(layer) == FN_LAYER {
            "Fn layer".to_owned()
        } else {
            format!("Layer {}", layer + 1)
        }
    });
    let firmware = snapshot.firmware.map(|[a, b, c]| format!("fw {a}.{b}.{c}"));
    [Some(head.to_owned()), layer, firmware].into_iter().flatten().collect::<Vec<_>>().join(" · ")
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
    use crate::snapshot::{ScreenState, ScreenUploadView};

    #[test]
    fn tooltip_texts() {
        assert_eq!(tooltip(Phase::Disconnected, None), "open-hm80: keyboard not connected");
        assert_eq!(tooltip(Phase::Busy, None), "open-hm80: port busy, close HM Driver");
        assert_eq!(tooltip(Phase::Active, None), "open-hm80: syncing");
        assert_eq!(tooltip(Phase::Listening, None), "open-hm80: listening");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::NotPaired)), "open-hm80: needs attention");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::ProfileCorrupt)), "open-hm80: needs attention");
        assert_eq!(tooltip(Phase::Listening, Some(Attention::Halted)), "open-hm80: halted, listening only");
        assert_eq!(
            tooltip(Phase::Listening, Some(Attention::BrokenFirmware)),
            "open-hm80: broken firmware, listening only"
        );
    }

    #[test]
    fn tray_icons() {
        assert_eq!(look(Phase::Disconnected, None), Look::Offline);
        assert_eq!(look(Phase::Busy, None), Look::Stopped);
        assert_eq!(look(Phase::Active, None), Look::Syncing);
        assert_eq!(look(Phase::Listening, None), Look::Listening);
        assert_eq!(look(Phase::Listening, Some(Attention::NotPaired)), Look::Attention);
        assert_eq!(look(Phase::Listening, Some(Attention::ProfileChanged)), Look::Attention);
        assert_eq!(look(Phase::Listening, Some(Attention::Halted)), Look::Stopped);
        assert_eq!(look(Phase::Listening, Some(Attention::BrokenFirmware)), Look::Stopped);
        for icon in [Look::Syncing, Look::Listening, Look::Attention, Look::Stopped, Look::Offline] {
            let image = icon.image();
            assert_eq!((image.width(), image.height(), image.rgba().len()), (32, 32, 32 * 32 * 4));
        }
    }

    #[test]
    fn status_lines() {
        let at = |phase, attention| Snapshot { phase, attention, ..Snapshot::default() };
        assert_eq!(status_line(&at(Phase::Disconnected, None)), "Keyboard not connected");
        assert_eq!(status_line(&at(Phase::Busy, None)), "Port busy · close HM Driver");
        assert_eq!(status_line(&at(Phase::Listening, None)), "Listening only");
        let changed = Attention::FirmwareChanged { paired: [2, 5, 7], current: [2, 5, 9] };
        let listening = Snapshot { firmware: Some([2, 5, 9]), ..at(Phase::Listening, Some(changed)) };
        assert_eq!(status_line(&listening), "Needs attention · firmware changed · fw 2.5.9");
        assert_eq!(status_line(&at(Phase::Listening, Some(Attention::Halted))), "Halted · listening only");

        let syncing = Snapshot { firmware: Some([2, 5, 9]), active_layer: Some(0), ..at(Phase::Active, None) };
        assert_eq!(status_line(&syncing), "Syncing · Layer 1 · fw 2.5.9");
        assert_eq!(
            status_line(&Snapshot { active_layer: Some(5), ..syncing.clone() }),
            "Syncing · Fn layer · fw 2.5.9"
        );
        assert_eq!(status_line(&Snapshot { calibrating: true, ..syncing.clone() }), "Calibrating");

        let upload = |state, sent| Snapshot {
            screen_upload: Some(ScreenUploadView { state, sent, total: 1000, idle_secs: None, error: None }),
            ..syncing.clone()
        };
        assert_eq!(status_line(&upload(ScreenState::Waiting, 0)), "Uploading 0%");
        assert_eq!(status_line(&upload(ScreenState::Sending, 449)), "Uploading 40%");
        assert_eq!(status_line(&upload(ScreenState::Sending, 450)), "Uploading 45%");
        assert_eq!(status_line(&upload(ScreenState::Done, 1000)), "Syncing · Layer 1 · fw 2.5.9");
        // A listening keyboard reports no layer: the line does not guess one.
        assert_eq!(status_line(&Snapshot { phase: Phase::Listening, ..syncing }), "Listening only · fw 2.5.9");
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
