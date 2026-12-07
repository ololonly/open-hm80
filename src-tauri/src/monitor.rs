use std::ops::ControlFlow;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use hm80_serial::{find_port, open, serve, Error};
use tauri::{AppHandle, Emitter, Manager};

use crate::snapshot::{Phase, Snapshot};
use crate::sync::Core;

/// The shared core, locked.
pub fn lock(app: &AppHandle) -> MutexGuard<'_, Core> {
    app.state::<Mutex<Core>>().inner().lock().unwrap_or_else(PoisonError::into_inner)
}

/// Emit the snapshot if it changed, and let the tray follow it.
pub fn emit(app: &AppHandle, snapshot: Option<Snapshot>) {
    if let Some(snapshot) = snapshot {
        crate::tray::follow(app, &snapshot);
        // Fails only if the payload can not be serialized, and a snapshot always can.
        let _ = app.emit("state", snapshot);
    }
}

/// Find the keyboard, serve it, and reconnect forever. The keyboard replugs itself in some states, so
/// reconnecting must not need the user. Every connection gets a fresh `Host` in listen mode; [`Core::turn`]
/// decides whether it becomes active.
pub fn run(app: &AppHandle) {
    let publish = |snapshot: Snapshot| {
        let mut core = lock(app);
        emit(app, core.publish(snapshot));
    };
    loop {
        match find_port().and_then(|name| open(&name).map(|port| (name, port))) {
            Ok((name, port)) => {
                let result = serve(port, |host| {
                    let mut core = lock(app);
                    let out = core.turn(host);
                    emit(app, core.publish(Snapshot::connected(host, &name)));
                    ControlFlow::Continue(out)
                });
                lock(app).disconnected();
                let error = result.err().map(|e| format!("The keyboard disconnected: {e}"));
                publish(Snapshot::offline(Phase::Disconnected, error));
            }
            Err(Error::NoDevice) => publish(Snapshot::offline(Phase::Disconnected, None)),
            Err(e @ Error::Busy(_)) => {
                publish(Snapshot::offline(
                    Phase::Busy,
                    Some(format!("{e}. Close HM Driver, including its tray icon.")),
                ));
            }
            Err(e) => publish(Snapshot::offline(Phase::Disconnected, Some(e.to_string()))),
        }
        thread::sleep(Duration::from_secs(1));
    }
}
