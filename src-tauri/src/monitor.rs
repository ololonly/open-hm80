use std::ops::ControlFlow;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use hm80_serial::{find_port, listen, open, Error};
use tauri::{AppHandle, Emitter, Manager};

use crate::snapshot::{Phase, Snapshot};

/// Find the keyboard, listen to it, and reconnect forever, the way `examples/listen.rs` in hm80-serial does.
/// The keyboard replugs itself in some states, so reconnecting must not need the user.
pub fn run(app: &AppHandle) {
    let mut sent = None;
    let mut publish = |snapshot: Snapshot| {
        let due = changed(&mut sent, &snapshot);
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

/// True when `snapshot` differs from the last one sent, and then remembers it. A snapshot only changes when a
/// packet arrives, so the emit rate is bounded by the keyboard's heartbeat (about 33 Hz); no throttling needed.
fn changed(sent: &mut Option<Snapshot>, snapshot: &Snapshot) -> bool {
    let due = sent.as_ref() != Some(snapshot);
    if due {
        *sent = Some(snapshot.clone());
    }
    due
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_every_change_and_never_a_repeat() {
        let mut sent = None;
        let listening = Snapshot { phase: Phase::Listening, heartbeats: 1, ..Snapshot::default() };
        let later = Snapshot { heartbeats: 2, ..listening.clone() };
        assert!(changed(&mut sent, &Snapshot::default()), "first");
        assert!(!changed(&mut sent, &Snapshot::default()), "nothing changed");
        assert!(changed(&mut sent, &listening), "phase change");
        assert!(changed(&mut sent, &later), "next heartbeat goes out at once");
        assert!(!changed(&mut sent, &later), "repeat");
    }
}
