//! Desktop app for the HM80. The core holds the keyboard's port on its own thread, independent of any window,
//! and publishes what it hears as [`Snapshot`]s.
//!
//! It only writes to the keyboard through `hm80_serial::serve`, and only once [`sync::decide`] allows it: the
//! profile file loaded, and it and the keyboard's firmware are what the user confirmed when pairing. Otherwise it
//! keeps listening and says why in [`Snapshot::attention`].

mod monitor;
mod snapshot;
mod store;
mod sync;
mod tray;
mod update;

use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use hm80_core::{Actuation, GlobalEdit, KeyMode, LIGHTING_SIZE};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_dialog::DialogExt;

pub use snapshot::{LiveKey, Phase, ProfileStatus, Snapshot};
pub use sync::{decide, Attention, Decision};

use monitor::{emit, lock};
use snapshot::{ActionGroupView, ModesView, ProfileView};

/// Run `f` on the core, then publish what it changed.
fn with_core<T>(app: &AppHandle, f: impl FnOnce(&mut sync::Core) -> T) -> T {
    let mut core = lock(app);
    let result = f(&mut core);
    emit(app, core.republish());
    result
}

/// The latest snapshot, for a window that just opened.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri hands commands their arguments by value.
fn get_state(app: AppHandle) -> Snapshot {
    lock(&app).snapshot().clone()
}

/// The profile to show: the pending import if there is one, else the stored profile.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn get_profile(app: AppHandle) -> Option<ProfileView> {
    lock(&app).shown_profile().map(ProfileView::of)
}

/// The calibration table the keyboard sent in this connection: one slot per key, `null` where none arrived.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn get_calibration(app: AppHandle) -> Vec<Option<snapshot::CalibrationView>> {
    lock(&app).calibration_view()
}

/// Keep a `.hmc` file as the pending profile. Nothing is replaced or activated until `confirm_pairing`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn import_profile(app: AppHandle, bytes: Vec<u8>, name: String) -> Result<(), String> {
    with_core(&app, |core| core.import(&bytes, &name))
}

/// Drop the pending profile.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn discard_import(app: AppHandle) {
    with_core(&app, sync::Core::discard_import);
}

/// Make the pending (or stored) profile the master copy for the keyboard's firmware, which must be `firmware`:
/// the version the user was shown.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn confirm_pairing(app: AppHandle, firmware: [u8; 3]) -> Result<(), String> {
    with_core(&app, |core| core.confirm_pairing(firmware))
}

/// Ask where to save the stored profile as a `.hmc` file and write it there. Returns the chosen path, or `None` if
/// the user cancelled. The dialog is blocking, so the command is async: it runs off the main thread.
#[tauri::command]
async fn save_profile(app: AppHandle) -> Result<Option<String>, String> {
    let bytes = lock(&app).export()?;
    let Some(path) = app
        .dialog()
        .file()
        .set_title("Export the profile")
        .set_file_name("config.m14.hmc")
        .add_filter("HM80 profile", &["hmc"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

/// Set actuation and rapid trigger distances (0.01 mm) of `keys` on `layer`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_actuation(
    app: AppHandle,
    layer: usize,
    keys: Vec<usize>,
    init: u8,
    press: u16,
    release: u16,
) -> Result<(), String> {
    with_core(&app, |core| core.set_actuation(layer, &keys, Actuation { init, press, release }))
}

/// Every action a key can be given, grouped and named. Static data.
#[tauri::command]
fn get_actions() -> Vec<ActionGroupView> {
    snapshot::catalog()
}

/// Make `keys` on `layer` plain keys sending `action` (`[type][code][extra]`).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn assign_action(app: AppHandle, layer: usize, keys: Vec<usize>, action: [u8; 3]) -> Result<(), String> {
    with_core(&app, |core| core.assign(layer, &keys, action))
}

/// Every key mode the app can set, and the ranges of count and time. Static data.
#[tauri::command]
fn get_modes() -> ModesView {
    snapshot::modes()
}

/// Give `keys` on `layer` key mode `mode` (the record's mode byte) with its action, second action, count and time
/// in ms, and whether the firmware adds 1-5 ms at random to each wait. Values the mode does not use are ignored.
#[tauri::command]
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn set_key_mode(
    app: AppHandle,
    layer: usize,
    keys: Vec<usize>,
    mode: u8,
    action: [u8; 3],
    action2: Option<[u8; 3]>,
    count: u16,
    time: u16,
    jitter: bool,
) -> Result<(), String> {
    with_core(&app, |core| core.set_mode(layer, &keys, KeyMode::from(mode), action, action2, count, time, jitter))
}

/// Put `keys` on `layer` back to their factory assignment.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn restore_keys(app: AppHandle, layer: usize, keys: Vec<usize>) -> Result<(), String> {
    with_core(&app, |core| core.restore(layer, &keys))
}

/// Write one layer's lighting struct to the keyboard.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_lighting(app: AppHandle, layer: usize, lighting: [u8; LIGHTING_SIZE]) -> Result<(), String> {
    with_core(&app, |core| core.set_lighting(layer, lighting))
}

/// Turn all lights on or off.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_lights_on(app: AppHandle, on: bool) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::LightsOn(on)))
}

/// Turn the lights off after `minutes` idle minutes, 0 for never.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_auto_off(app: AppHandle, minutes: u8) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::AutoOff(minutes)))
}

/// Turn the indicator light on or off.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_indicator(app: AppHandle, on: bool) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::Indicator(on)))
}

/// Lock or unlock the Win key on `layer`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_win_lock(app: AppHandle, layer: usize, locked: bool) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::WinLock { layer, locked }))
}

/// Switch the keyboard to `layer` (0-4; the Fn layer is only reached by holding Fn).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_active_layer(app: AppHandle, layer: usize) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::ActiveLayer(layer)))
}

/// Make keys `a` and `b` SOCD pair `pair` (0-1) of `layer` (0-2): while both are held, the last pressed wins.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_socd_pair(app: AppHandle, layer: usize, pair: usize, a: usize, b: usize) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::SocdPair { layer, pair, keys: Some([a, b]) }))
}

/// Clear SOCD pair `pair` of `layer`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn clear_socd_pair(app: AppHandle, layer: usize, pair: usize) -> Result<(), String> {
    with_core(&app, |core| core.set_global(GlobalEdit::SocdPair { layer, pair, keys: None }))
}

/// Start calibrating: the keyboard measures each key pressed slowly to the bottom (`19 01`).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn start_calibration(app: AppHandle) -> Result<(), String> {
    with_core(&app, sync::Core::start_calibration)
}

/// Stop calibrating and save what was measured (`19 00`).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn stop_calibration(app: AppHandle) -> Result<(), String> {
    with_core(&app, sync::Core::stop_calibration)
}

/// Upload an image to the keyboard's screen. The body is raw RGBA bytes (a JSON array would be ~15 MB of numbers
/// for a long GIF): `Screen-Frames` frames of `Screen-Width × Screen-Height` pixels back to back, already scaled to
/// fit. `Screen-Ext` is the file's extension; `Screen-Delay` is the GIF's one delay in ms (0 for a still image);
/// `Screen-Alpha` is `true` for PNG only. See [`sync::screen_upload_file`].
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn start_screen_upload(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(rgba) = request.body() else {
        return Err("The image must be sent as raw bytes.".into());
    };
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| format!("The {name} header is missing."))
    };
    let number = |name: &str| header(name)?.parse::<u16>().map_err(|_| format!("The {name} header is not a number."));
    let file = sync::screen_upload_file(
        header("Screen-Ext")?,
        number("Screen-Width")?,
        number("Screen-Height")?,
        number("Screen-Frames")?,
        number("Screen-Delay")?,
        header("Screen-Alpha")? == "true",
        rgba,
    )?;
    with_core(&app, |core| core.start_screen_upload(file))
}

/// Cancel the running screen upload (`1D 06`).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn cancel_screen_upload(app: AppHandle) {
    with_core(&app, sync::Core::cancel_screen_upload);
}

/// Where checking for and installing updates stands, for a window that just opened; changes arrive as `update`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn get_update(app: AppHandle) -> update::UpdateView {
    update::view(&app)
}

/// Check for updates now, like the tray's Check for updates. The answer arrives as `update`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn check_for_updates(app: AppHandle) {
    update::check_now(&app);
}

/// Install the update found, restarting the app. Refused while an import waits, calibrating or uploading to the
/// screen; the reason arrives as `update`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn install_update(app: AppHandle) {
    update::install_now(&app);
}

/// "Later": do not ask about this version again until the user checks by hand.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn dismiss_update(app: AppHandle) {
    update::later(&app);
}

/// Turn background update checks on or off; kept in `settings.json`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn set_auto_update(app: AppHandle, on: bool) -> Result<(), String> {
    update::set_auto(&app, on)
}

/// Stop a calibration run so the keyboard is not left measuring, and cancel a screen upload so it is not left
/// waiting for chunks, then wait up to `wait` for the core thread to write that. The wait is bounded: a stalled port
/// must not hang the caller. Returns whether it was written (or nothing had to be).
fn stop_runs_within(app: &AppHandle, wait: Duration) -> bool {
    // Refused only when not syncing, and then the core already ended the run.
    let _ = with_core(app, sync::Core::stop_calibration);
    with_core(app, sync::Core::cancel_screen_upload);
    let deadline = Instant::now() + wait;
    loop {
        let unsent = {
            let core = lock(app);
            core.calibration_unsent() || core.screen_unsent()
        };
        if !unsent {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Start the app: load the profile, put the icon in the tray, start the core and update threads, then open the
/// window unless autostart launched the app.
///
/// # Panics
/// If Tauri fails to start.
pub fn run() {
    let app = tauri::Builder::default()
        // First: a second instance must exit before any other setup, and never reach the port or the profile.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !args.iter().any(|arg| arg == tray::AUTOSTART_ARG) {
                tray::open_window(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Like the reference, closing the window ends a calibration run and keeps what was measured; it also cancels a
        // screen upload. The core thread writes them on its next turn; the app keeps running, so nothing waits here.
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Destroyed) {
                stop_runs_within(window.app_handle(), Duration::ZERO);
            }
        })
        .setup(|app| {
            // %APPDATA%\<identifier> on Windows.
            let dir = app.path().app_data_dir()?;
            app.manage(Mutex::new(sync::Core::new(store::Store::new(dir.clone()))));
            tray::create(app.handle())?;
            let handle = app.handle().clone();
            thread::Builder::new().name("hm80-core".into()).spawn(move || monitor::run(&handle))?;
            update::start(app.handle(), dir)?;
            if !std::env::args_os().any(|arg| arg == tray::AUTOSTART_ARG) {
                tray::open_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_profile,
            get_calibration,
            import_profile,
            discard_import,
            confirm_pairing,
            save_profile,
            set_actuation,
            get_actions,
            assign_action,
            get_modes,
            set_key_mode,
            restore_keys,
            set_lighting,
            set_lights_on,
            set_auto_off,
            set_indicator,
            set_win_lock,
            set_active_layer,
            set_socd_pair,
            clear_socd_pair,
            start_calibration,
            stop_calibration,
            start_screen_upload,
            cancel_screen_upload,
            get_update,
            check_for_updates,
            install_update,
            dismiss_update,
            set_auto_update
        ])
        .build(tauri::generate_context!())
        .expect("error while running the Tauri application");
    app.run(|_, event| {
        // Closing the last window must not end the app; Quit exits with a code and is not prevented.
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            api.prevent_exit();
        }
    });
}
