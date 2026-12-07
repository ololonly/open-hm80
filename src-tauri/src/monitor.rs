use std::ops::ControlFlow;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hm80_serial::{find_port, listen, open, Error};
use tauri::{AppHandle, Emitter, Manager};

use crate::snapshot::{Phase, Snapshot};

/// Heartbeats arrive about 33 times a second; the window needs no more than that.
const EMIT_INTERVAL: Duration = Duration::from_millis(33);

/// Find the keyboard, listen to it, and reconnect forever, the way `examples/listen.rs` in hm80-serial does.
/// The keyboard replugs itself in some states, so reconnecting must not need the user.
pub fn run(app: &AppHandle) {
    let mut throttle = Throttle::default();
    let mut publish = |snapshot: Snapshot| {
        let due = throttle.due(&snapshot);
        *app.state::<Mutex<Snapshot>>().lock().unwrap_or_else(PoisonError::into_inner) = snapshot.clone();
        if due {
            // Fails only if the payload can not be serialized, and a snapshot always can.
            let _ = app.emit("state", snapshot);
        }
    };
    loop {
        match find_port().and_then(|name| open(&name).map(|port| (name, port))) {
            Ok((name, port)) => {
                // `listen` starts a new Host for this connection. It only needs `Read`, so it can not write.
                let result = listen(port, |host| {
                    publish(Snapshot::listening(host, &name));
                    ControlFlow::Continue(())
                });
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

/// Decides which snapshots go to the window: every phase change at once, other changes at most every
/// [`EMIT_INTERVAL`]. It compares with the last snapshot sent, so a change held back is sent with the next
/// call, and the listen loop calls at least every read timeout.
#[derive(Default)]
struct Throttle {
    sent: Option<(Snapshot, Instant)>,
}

impl Throttle {
    fn due(&mut self, snapshot: &Snapshot) -> bool {
        let due = match &self.sent {
            None => true,
            Some((sent, at)) => sent.phase != snapshot.phase || (sent != snapshot && at.elapsed() >= EMIT_INTERVAL),
        };
        if due {
            self.sent = Some((snapshot.clone(), Instant::now()));
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_sends_phase_changes_at_once_and_holds_back_the_rest() {
        let mut throttle = Throttle::default();
        let listening = Snapshot { phase: Phase::Listening, heartbeats: 1, ..Snapshot::default() };
        let later = Snapshot { heartbeats: 2, ..listening.clone() };
        assert!(throttle.due(&Snapshot::default()));
        assert!(!throttle.due(&Snapshot::default()), "nothing changed");
        assert!(throttle.due(&listening), "phase change");
        assert!(!throttle.due(&later), "too soon");
        thread::sleep(EMIT_INTERVAL);
        assert!(throttle.due(&later), "held-back change goes out with the next call");
        assert!(throttle.due(&Snapshot::default()), "phase change");
    }
}
