use hm80_core::{
    socd_pairs, Field, FirmwareVersion, HaltReason, Host, KeyBinding, Mode, Profile, CATALOG, COUNT_RANGE,
    GLOBALS_SIZE, LAYERS, LIGHTING_SIZE, MODES, NKEYS, SOCD_LAYERS, SOCD_PAIRS, TIME_RANGE,
};
use serde::Serialize;

use crate::sync::Attention;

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
    /// Answering the keyboard; the stored profile is the master copy of its per-key settings.
    Active,
}

/// Whether the stored profile file could be used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileStatus {
    /// It loaded.
    Ok,
    /// There is none.
    #[default]
    Missing,
    /// It could not be read or is not an HM80 profile.
    Corrupt,
}

/// Live travel of the key that moved last, in micrometers. Mirrors `RealtimeReport` in `src/session/session.ts`.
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
#[allow(clippy::struct_excessive_bools)] // a view for the window: independent flags, not a state machine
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
    /// Why the app keeps listening and needs the user, while connected.
    pub attention: Option<Attention>,
    /// Per-key records the keyboard downloaded on this connection.
    pub pulled: u64,
    /// Per-layer lighting structs as the host has them.
    pub lighting: [Option<[u8; LIGHTING_SIZE]>; LAYERS],
    /// The global settings block as the host has it.
    pub globals: Option<[u8; GLOBALS_SIZE]>,
    /// The layer the keyboard is on (global block byte 0), if it is a layer.
    pub active_layer: Option<u8>,
    /// The SOCD pairs of layers 0-2 in the global block as the host has it: two key indices per set slot.
    pub socd: Option<[[Option<[u8; 2]>; SOCD_PAIRS]; SOCD_LAYERS]>,
    /// Whether lighting and global settings can be changed now: syncing, and the keyboard has reported them.
    pub live_settings: bool,
    /// Whether the stored profile file could be used.
    pub profile_status: ProfileStatus,
    /// Why the stored profile file could not be used, if it is corrupt.
    pub profile_error: Option<String>,
    /// Bumps when the profile `get_profile` returns changes.
    pub profile_rev: u64,
    /// Bumps when the table `get_calibration` returns changes; empty again after a disconnect.
    pub calibration_rev: u64,
    /// How many keys have reported their calibration in this connection.
    pub calibration_keys: usize,
    /// Whether the keyboard was told to start calibrating and not yet to stop, in this connection.
    pub calibrating: bool,
    /// The latest screen upload of this app run, `None` before the first. Progress is throttled.
    pub screen_upload: Option<ScreenUploadView>,
    /// Name of the imported file waiting for confirmation.
    pub pending_import: Option<String>,
    /// The firmware version the pairing was confirmed for.
    pub paired_firmware: Option<[u8; 3]>,
}

/// Where a screen upload stands. Mirrors `ScreenState` in `src/session/session.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenState {
    /// Announced; the keyboard erases its stored image, then asks for the file.
    Waiting,
    /// The keyboard pulls the file.
    Sending,
    /// The keyboard has the whole file.
    Done,
    /// The user cancelled it.
    Cancelled,
    /// The keyboard asked for something outside the file; the app cancelled it.
    Failed,
    /// The keyboard disconnected or the app stopped answering it.
    Interrupted,
}

impl ScreenState {
    /// Whether the upload still runs.
    #[must_use]
    pub fn running(self) -> bool {
        matches!(self, Self::Waiting | Self::Sending)
    }
}

/// A screen upload for the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenUploadView {
    pub state: ScreenState,
    /// Bytes of the file sent so far, and its length.
    pub sent: usize,
    pub total: usize,
    /// While running: whole seconds since the keyboard last asked for a chunk (or since the upload started).
    pub idle_secs: Option<u64>,
    /// Why it failed.
    pub error: Option<String>,
}

/// Calibration of one key as the keyboard reported it. `status`: 2 ok, 1 failed, 0 never calibrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CalibrationView {
    pub status: u8,
    pub rest: u16,
    pub bottom: u16,
    /// Whether the keyboard measured this key in the latest calibration run of this connection.
    pub measured: bool,
}

/// One per-key record with every field, for the window. Distances are in 0.01 mm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRecord {
    pub travel: u16,
    pub init: u16,
    pub press: u16,
    pub release: u16,
    pub mode: u16,
    /// What the key sends: `[type][code][extra]`.
    pub action: [u8; 3],
    pub action2: [u8; 3],
    pub count: u16,
    /// In ms, without the jitter bit.
    pub time: u16,
    /// Whether the firmware adds 1-5 ms at random to each wait (bit 15 of the stored time).
    pub jitter: bool,
    /// A short name for `action` ([`hm80_core::Action::label`]).
    pub label: String,
    /// A short name for `action2`.
    pub label2: String,
    /// The mode's name ([`hm80_core::KeyMode::name`]) and tag for the drawn keyboard, empty for Press.
    pub mode_name: String,
    pub mode_tag: &'static str,
    /// The action the key has out of the box on this layer ([`KeyBinding::factory`]).
    pub factory: [u8; 3],
}

/// An action the app offers, with its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ActionChoice {
    pub action: [u8; 3],
    pub label: &'static str,
}

/// A group of actions the app offers ([`CATALOG`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionGroupView {
    pub name: &'static str,
    pub actions: Vec<ActionChoice>,
}

/// Every action a key can be given, grouped.
#[must_use]
pub fn catalog() -> Vec<ActionGroupView> {
    CATALOG
        .iter()
        .map(|group| ActionGroupView {
            name: group.name,
            actions: group.actions().map(|(action, label)| ActionChoice { action: action.0, label }).collect(),
        })
        .collect()
}

/// A mode the app can set ([`MODES`]): its byte and how the form presents it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModeView {
    pub mode: u8,
    pub name: &'static str,
    pub tag: &'static str,
    pub action: &'static str,
    pub action2: Option<&'static str>,
    pub count: Option<&'static str>,
    pub time: Option<&'static str>,
    /// Whether the mode takes the random 1-5 ms delay.
    pub jitter: bool,
}

/// Every mode the app can set, and the ranges of count and time where a mode uses them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModesView {
    pub modes: Vec<ModeView>,
    pub count: [u16; 2],
    pub time: [u16; 2],
}

/// The modes, for the window. Static data.
#[must_use]
pub fn modes() -> ModesView {
    ModesView {
        modes: MODES
            .iter()
            .map(|m| ModeView {
                mode: m.mode.into(),
                name: m.name,
                tag: m.tag,
                action: m.action,
                action2: m.action2,
                count: m.count,
                time: m.time,
                jitter: m.jitter,
            })
            .collect(),
        count: [*COUNT_RANGE.start(), *COUNT_RANGE.end()],
        time: [*TIME_RANGE.start(), *TIME_RANGE.end()],
    }
}

/// The profile as the window shows it: the layer names, and `keys[layer][key]` for every real key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileView {
    pub names: [String; LAYERS],
    pub keys: Vec<Vec<KeyRecord>>,
}

impl ProfileView {
    /// Read every layer name and real key record of `profile`.
    #[must_use]
    pub fn of(profile: &Profile) -> Self {
        let record = |layer, key| {
            let get = |field| profile.get(layer, key, field).expect("a real key");
            let binding = profile.binding(layer, key).expect("a real key");
            KeyRecord {
                travel: get(Field::Travel),
                init: get(Field::Init),
                press: get(Field::Press),
                release: get(Field::Release),
                mode: get(Field::Mode),
                action: binding.action.0,
                action2: binding.action2.0,
                count: binding.count,
                time: binding.time,
                jitter: binding.jitter,
                label: binding.action.label(),
                label2: binding.action2.label(),
                mode_name: binding.mode.name(),
                mode_tag: binding.mode.tag(),
                factory: KeyBinding::factory(layer, key).expect("a real key").action.0,
            }
        };
        Self {
            names: std::array::from_fn(|layer| profile.name(layer).expect("a layer")),
            keys: (0..LAYERS).map(|layer| (0..NKEYS).map(|key| record(layer, key)).collect()).collect(),
        }
    }
}

impl Snapshot {
    /// No connection, with an optional problem to show.
    #[must_use]
    pub fn offline(phase: Phase, error: Option<String>) -> Self {
        Self { phase, error, ..Self::default() }
    }

    /// A connection on `port`. The profile and pairing fields are filled in by `Core::publish`.
    #[must_use]
    pub fn connected(host: &Host, port: &str) -> Self {
        let identity = host.identity();
        let firmware = identity.map(|id| id.firmware);
        let active = host.mode() == Mode::Active;
        Self {
            phase: if active { Phase::Active } else { Phase::Listening },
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
            pulled: host.pulled(),
            lighting: *host.lighting(),
            globals: host.globals().copied(),
            active_layer: host.globals().map(|g| g[0]).filter(|&layer| usize::from(layer) < LAYERS),
            socd: host.globals().map(socd_pairs),
            live_settings: active && host.ready(),
            ..Self::default()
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

        let snap = Snapshot::connected(&host, "COM5");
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
        assert_eq!(
            (json["liveSettings"].clone(), json["lighting"][5].clone()),
            (false.into(), serde_json::Value::Null)
        );
        assert_eq!(json["profileStatus"], "missing");
    }

    #[test]
    fn broken_firmware_and_halt() {
        let mut host = Host::new();
        host.handle(&heartbeat([2, 5, 8], 0xff, 0));
        host.handle(&pkt(&[cmd::FIRMWARE_REQUEST]));

        let snap = Snapshot::connected(&host, "COM5");
        assert!(!snap.firmware_known && snap.firmware_broken);
        assert_eq!((snap.halt, snap.firmware_requests, snap.realtime), (Some("firmware-request"), 1, None));
        assert_eq!(serde_json::to_value(&snap).expect("serializes")["halt"], "firmware-request");
    }

    #[test]
    fn profile_view_has_every_field_of_every_key() {
        let view = ProfileView::of(&crate::store::tests::profile(100));
        assert_eq!(view.names, ["Layer1", "Layer2", "Layer3", "Layer4", "Layer5", "Fn"]);
        assert_eq!(view.keys.len(), LAYERS);
        assert!(view.keys.iter().all(|layer| layer.len() == NKEYS));
        assert_eq!(view.keys[0][0].press, 100, "the edited key");
        // Key 47 on layer 0, as tests/fixtures.json has it from the reference.
        assert_eq!(
            view.keys[0][47],
            KeyRecord {
                travel: 330,
                init: 0,
                press: 200,
                release: 200,
                mode: 0,
                action: [0x00, 0x04, 0xff],
                action2: [0x00, 0x07, 0xff],
                count: 10,
                time: 10,
                jitter: false,
                label: "A".into(),
                label2: "D".into(),
                mode_name: "Press".into(),
                mode_tag: "",
                factory: [0x00, 0x04, 0xff],
            }
        );
        assert_eq!((view.keys[5][60].label.as_str(), view.keys[5][60].factory), ("L1", [4, 2, 0xff]));
        assert_eq!(view.keys[5][0].label, "Nothing");

        let json = serde_json::to_value(&view).expect("serializes");
        assert_eq!(json["names"][5], "Fn");
        assert_eq!(json["keys"][0][47]["action2"], serde_json::json!([0, 7, 255]));
        assert_eq!(json["keys"][5][83]["travel"], view.keys[5][83].travel);
        assert_eq!(json["keys"][0][47]["label"], "A");
        assert_eq!(
            (json["keys"][0][47]["label2"].clone(), json["keys"][0][47]["modeTag"].clone()),
            ("D".into(), "".into())
        );
    }

    #[test]
    fn a_key_mode_reads_without_the_jitter_bit() {
        let mut profile = crate::store::tests::profile(100);
        profile.set(0, 3, Field::Mode, 4).expect("a key");
        profile.set(0, 3, Field::Time, 0x8000 + 40).expect("a key");
        profile.set(1, 3, Field::Mode, 5).expect("a key");
        let view = ProfileView::of(&profile);
        let rapid = &view.keys[0][3];
        assert_eq!(
            (rapid.time, rapid.jitter, rapid.mode_name.as_str(), rapid.mode_tag),
            (40, true, "Rapid fire", "RF")
        );
        assert_eq!((view.keys[1][3].mode_tag, view.keys[1][3].mode_name.starts_with("Cover")), ("SOCD", true));
    }

    #[test]
    fn the_modes_serialize_for_the_window() {
        let json = serde_json::to_value(modes()).expect("serializes");
        assert_eq!(
            (json["count"].clone(), json["time"].clone()),
            (serde_json::json!([1, 1000]), serde_json::json!([5, 5000]))
        );
        assert_eq!(json["modes"].as_array().map(Vec::len), Some(MODES.len()));
        assert_eq!(
            json["modes"][2],
            serde_json::json!({ "mode": 2, "name": "Short/Long", "tag": "S/L", "action": "Tap", "action2": "Hold",
                                "count": null, "time": "Hold after", "jitter": false })
        );
    }

    #[test]
    fn the_catalog_serializes_for_the_window() {
        let json = serde_json::to_value(catalog()).expect("serializes");
        assert_eq!(json[0]["name"], "Keys");
        assert_eq!(json[0]["actions"][0], serde_json::json!({ "action": [0, 4, 255], "label": "A" }));
        assert_eq!(json.as_array().map(Vec::len), Some(CATALOG.len()));
    }

    #[test]
    fn attention_is_machine_readable() {
        let snap = Snapshot {
            phase: Phase::Active,
            attention: Some(Attention::FirmwareChanged { paired: [2, 5, 7], current: [2, 5, 9] }),
            ..Snapshot::default()
        };
        let json = serde_json::to_value(&snap).expect("serializes");
        assert_eq!(json["phase"], "active");
        assert_eq!(
            json["attention"],
            serde_json::json!({ "kind": "firmware-changed", "paired": [2, 5, 7], "current": [2, 5, 9] })
        );
        let not_paired = serde_json::to_value(Attention::NotPaired).expect("serializes");
        assert_eq!(not_paired, serde_json::json!({ "kind": "not-paired" }));
    }
}
