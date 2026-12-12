use std::ops::ControlFlow;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use hm80_core::FirmwareVersion;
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

/// The state of a connection worth a log line: it changes when the keyboard reports its firmware, when syncing
/// starts, when the reason for listening changes and on a halt, never with a heartbeat.
fn connection_line(snapshot: &Snapshot) -> String {
    let state = match (snapshot.halt, snapshot.phase) {
        (Some(reason), _) => format!("halted ({reason})"),
        (None, Phase::Active) => "syncing".into(),
        (None, _) => snapshot.attention.map_or_else(|| "listening".into(), |why| format!("listening ({why:?})")),
    };
    let firmware = snapshot.firmware.map_or_else(|| "not reported yet".into(), |v| FirmwareVersion(v).to_string());
    format!("{}: {state}, firmware {firmware}", snapshot.port.as_deref().unwrap_or("?"))
}

/// What the window shows after the core thread panicked.
fn panic_error(message: &str) -> String {
    format!("The app hit an internal error and is reconnecting to the keyboard ({message}). See log.txt.")
}

/// Find the keyboard, serve it, and reconnect forever. The keyboard replugs itself in some states, so
/// reconnecting must not need the user. Every connection gets a fresh `Host` in listen mode; [`Core::turn`]
/// decides whether it becomes active.
///
/// A panic in a connection does not end the thread: the unwind drops the port, so the keyboard sees the host go
/// silent, the core is told it disconnected, and the loop goes on like after an unplug.
pub fn run(app: &AppHandle) {
    let publish = |snapshot: Snapshot| {
        let mut core = lock(app);
        emit(app, core.publish(snapshot));
    };
    // The last line logged, so a state is logged when it changes and not on every turn.
    let mut logged = String::new();
    let mut log = |line: String| {
        if line != logged {
            crate::log::line(&line);
            logged = line;
        }
    };
    loop {
        // The core is behind a mutex that survives poisoning, and `disconnected` below resets what a turn leaves.
        let connection = catch_unwind(AssertUnwindSafe(|| {
            match find_port().and_then(|name| open(&name).map(|port| (name, port))) {
                Ok((name, port)) => {
                    let result = serve(port, |host| {
                        let mut core = lock(app);
                        let out = core.turn(host);
                        let snapshot = core.publish(Snapshot::connected(host, &name));
                        log(connection_line(core.snapshot()));
                        emit(app, snapshot);
                        ControlFlow::Continue(out)
                    });
                    lock(app).disconnected();
                    let error = result.err().map(|e| format!("The keyboard disconnected: {e}"));
                    log(error.clone().unwrap_or_else(|| "The keyboard disconnected".into()));
                    publish(Snapshot::offline(Phase::Disconnected, error));
                }
                Err(Error::NoDevice) => publish(Snapshot::offline(Phase::Disconnected, None)),
                Err(e @ Error::Busy(_)) => {
                    log(e.to_string());
                    publish(Snapshot::offline(
                        Phase::Busy,
                        Some(format!("{e}. Close HM Driver, including its tray icon.")),
                    ));
                }
                Err(e) => {
                    log(e.to_string());
                    publish(Snapshot::offline(Phase::Disconnected, Some(e.to_string())));
                }
            }
        }));
        if let Err(payload) = connection {
            // The panic hook has logged it with its location.
            lock(app).disconnected();
            let error = panic_error(crate::log::panic_message(&*payload));
            log(error.clone());
            publish(Snapshot::offline(Phase::Disconnected, Some(error)));
        }
        thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Attention;

    #[test]
    fn a_connection_is_logged_by_state_not_by_heartbeat() {
        let mut snapshot = Snapshot { phase: Phase::Listening, port: Some("COM5".into()), ..Snapshot::default() };
        assert_eq!(connection_line(&snapshot), "COM5: listening, firmware not reported yet");
        snapshot.firmware = Some([2, 5, 9]);
        snapshot.attention = Some(Attention::NotPaired);
        assert_eq!(connection_line(&snapshot), "COM5: listening (NotPaired), firmware 2.5.9");

        snapshot.attention = None;
        snapshot.phase = Phase::Active;
        let line = connection_line(&snapshot);
        assert_eq!(line, "COM5: syncing, firmware 2.5.9");
        snapshot.heartbeats += 1;
        snapshot.pulled += 1;
        assert_eq!(connection_line(&snapshot), line, "a heartbeat is not an event");

        snapshot.halt = Some("firmware-request");
        assert_eq!(connection_line(&snapshot), "COM5: halted (firmware-request), firmware 2.5.9");
    }

    #[test]
    fn a_panic_is_told_in_words() {
        let payload = std::panic::catch_unwind(|| panic!("a real key")).expect_err("panics");
        let error = panic_error(crate::log::panic_message(&*payload));
        assert!(error.contains("internal error") && error.contains("reconnecting") && error.contains("a real key"));
    }
}
