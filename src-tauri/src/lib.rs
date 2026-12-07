//! Desktop app for the HM80. The core holds the keyboard's port on its own thread, independent of any window,
//! and publishes what it hears as [`Snapshot`]s. Listen-only for now: nothing in this crate writes to the port.

mod monitor;
mod snapshot;

use std::sync::{Mutex, PoisonError};
use std::thread;

use tauri::{Manager, State};

pub use snapshot::{LiveKey, Phase, Snapshot};

/// The latest snapshot, for a window that just opened.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri hands commands their state by value.
fn get_state(state: State<'_, Mutex<Snapshot>>) -> Snapshot {
    state.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Start the app: the core thread, then the main window from `tauri.conf.json`.
///
/// # Panics
/// If Tauri fails to start.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(Mutex::new(Snapshot::default()));
            let handle = app.handle().clone();
            thread::Builder::new().name("hm80-core".into()).spawn(move || monitor::run(&handle))?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_state])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
