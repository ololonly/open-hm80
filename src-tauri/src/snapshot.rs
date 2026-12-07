use hm80_core::{FirmwareVersion, HaltReason, Host};
use serde::Serialize;

/// State of the connection to the keyboard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// No keyboard found, or it just went away.
    #[default]
    Disconnected,
    /// The port exists but another program holds it.
    Busy,
    /// Reading what the keyboard sends, writing nothing.
    Listening,
}

/// Live travel of the key that moved last, in micrometers. Mirrors `RealtimeReport` in `src/protocol/host.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveKey {
    /// Index of the key in the per-key table.
    pub key: u8,
    /// Whether the key is currently triggered.
    pub triggered: bool,
    /// Current depth.
    pub depth_um: i16,
    /// Depth where the key last released.
    pub release_at_um: i16,
    /// Deepest point of the current press.
    pub deepest_um: i16,
}

/// What the window shows. Field names follow `SessionState` in `src/session/session.ts`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Connection state.
    pub phase: Phase,
    /// The last connection problem, in words for the user.
    pub error: Option<String>,
    /// Name of the keyboard's serial port, such as `COM5`.
    pub port: Option<String>,
    /// Model from the latest heartbeat.
    pub model: Option<String>,
    /// Firmware version from the latest heartbeat.
    pub firmware: Option<[u8; 3]>,
    /// Whether the reference implementation was verified against this firmware.
    pub firmware_known: bool,
    /// Whether this is the firmware reported as broken.
    pub firmware_broken: bool,
    /// Heartbeats on this connection.
    pub heartbeats: u64,
    /// `firmware-request` or `identity-changed` once the host halted.
    pub halt: Option<&'static str>,
    /// Firmware requests on this connection. None is ever answered.
    pub firmware_requests: u64,
    /// Travel of the key that moved last.
    pub realtime: Option<LiveKey>,
}

impl Snapshot {
    /// No connection, with an optional problem to show.
    #[must_use]
    pub fn offline(phase: Phase, error: Option<String>) -> Self {
        Self { phase, error, ..Self::default() }
    }

    /// A connection on `port` that is being listened to.
    #[must_use]
    pub fn listening(host: &Host, port: &str) -> Self {
        let identity = host.identity();
        let firmware = identity.map(|id| id.firmware);
        Self {
            phase: Phase::Listening,
            error: None,
            port: Some(port.to_owned()),
            model: identity.map(|id| String::from_utf8_lossy(&id.model).into_owned()),
            firmware: firmware.map(|FirmwareVersion(v)| v),
            firmware_known: firmware.is_some_and(FirmwareVersion::is_known),
            firmware_broken: firmware.is_some_and(FirmwareVersion::is_broken),
            heartbeats: host.heartbeats(),
            halt: host.halt().map(|reason| match reason {
                HaltReason::FirmwareRequest => "firmware-request",
                HaltReason::IdentityChanged => "identity-changed",
            }),
            firmware_requests: host.firmware_requests(),
            realtime: host.realtime().map(|rt| LiveKey {
                key: rt.key,
                triggered: rt.triggered,
                depth_um: rt.depth_um,
                release_at_um: rt.release_at_um,
                deepest_um: rt.deepest_um,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hm80_core::{cmd, pkt, Packet};

    fn heartbeat(firmware: [u8; 3], key: u8, depth_um: i16) -> Packet {
        let mut body = [0; 31];
        body[0] = cmd::HEARTBEAT;
        body[1..5].copy_from_slice(b"m14a");
        body[6..9].copy_from_slice(&firmware);
        body[10] = key;
        body[11] = 1;
        body[12..14].copy_from_slice(&depth_um.to_le_bytes());
        pkt(&body)
    }

    #[test]
    fn snapshot_of_a_listening_host() {
        let mut host = Host::new();
        assert_eq!(host.handle(&heartbeat([2, 5, 9], 7, 1500)), None);
        assert_eq!(host.handle(&heartbeat([2, 5, 9], 9, 2000)), None);

        let snap = Snapshot::listening(&host, "COM5");
        assert_eq!(snap.phase, Phase::Listening);
        assert_eq!((snap.port.as_deref(), snap.model.as_deref()), (Some("COM5"), Some("m14a")));
        assert_eq!(snap.firmware, Some([2, 5, 9]));
        assert!(snap.firmware_known && !snap.firmware_broken);
        assert_eq!((snap.heartbeats, snap.halt, snap.firmware_requests), (2, None, 0));
        assert_eq!(
            snap.realtime,
            Some(LiveKey { key: 9, triggered: true, depth_um: 2000, release_at_um: 0, deepest_um: 0 })
        );

        let json = serde_json::to_value(&snap).expect("serializes");
        assert_eq!(json["phase"], "listening");
        assert_eq!(json["firmwareKnown"], true);
        assert_eq!(json["realtime"]["depthUm"], 2000);
    }

    #[test]
    fn broken_firmware_and_halt() {
        let mut host = Host::new();
        host.handle(&heartbeat([2, 5, 8], 0xff, 0));
        host.handle(&pkt(&[cmd::FIRMWARE_REQUEST]));

        let snap = Snapshot::listening(&host, "COM5");
        assert!(!snap.firmware_known && snap.firmware_broken);
        assert_eq!((snap.halt, snap.firmware_requests, snap.realtime), (Some("firmware-request"), 1, None));
        assert_eq!(serde_json::to_value(&snap).expect("serializes")["halt"], "firmware-request");
    }
}
