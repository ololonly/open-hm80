use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::constants::{cmd, FirmwareVersion, GLOBALS_SIZE, LAYERS, LIGHTING_SIZE, MODEL, NKEYS, SLOTS};
use crate::packet::{array, pkt, Packet};
use crate::profile::Profile;
use crate::screen::{ScreenCommand, ScreenProgress, Upload};

/// Heartbeats with the same model and firmware version that must be seen before the host may answer.
pub const MIN_STABLE_HEARTBEATS: u32 = 3;

/// Whether the host answers the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Packets are parsed; nothing is ever sent.
    Listen,
    /// The host answers heartbeats and record pulls; its profile is the master copy.
    Active,
}

/// Why the host stopped answering for the rest of this connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HaltReason {
    /// The keyboard asked for a firmware image. Answering would start a flash.
    FirmwareRequest,
    /// A heartbeat reported another model or firmware version than the one the host echoes.
    IdentityChanged,
}

/// Why [`Host::activate`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationBlocker {
    /// The host halted earlier in this connection.
    Halted(HaltReason),
    /// No heartbeat has arrived yet.
    NoHeartbeat,
    /// The device reports another model than the HM80.
    WrongModel([u8; 4]),
    /// Fewer than [`MIN_STABLE_HEARTBEATS`] consistent heartbeats so far.
    Unstable,
}

impl fmt::Display for ActivationBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Halted(HaltReason::FirmwareRequest) => f.write_str("the keyboard is asking for a firmware image"),
            Self::Halted(HaltReason::IdentityChanged) => {
                f.write_str("the keyboard changed its reported model or firmware mid-session")
            }
            Self::NoHeartbeat => f.write_str("no heartbeat from the keyboard yet"),
            Self::WrongModel(model) => {
                write!(f, "the device reports model \"{}\", not the HM80", String::from_utf8_lossy(model))
            }
            Self::Unstable => f.write_str("waiting for a few consistent heartbeats"),
        }
    }
}

impl std::error::Error for ActivationBlocker {}

/// What the keyboard says it is, in every heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// Four ASCII bytes, `m14a` for the HM80.
    pub model: [u8; 4],
    /// Version of the firmware it runs.
    pub firmware: FirmwareVersion,
}

/// Live travel of the key that moved last, as carried by every heartbeat. Depths are in micrometers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Realtime {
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

/// Calibration of one key, as reported by the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalibrationEntry {
    /// 2 = calibrated, 1 = failed, 0 = never.
    pub status: u8,
    /// Sensor reading at rest.
    pub rest: u16,
    /// Sensor reading at the bottom of the stroke.
    pub bottom: u16,
}

/// The two calibration commands the host can send. The reference also knows `02` (reset to factory calibration),
/// which it never sends (`gui.py:638`), so there is no way to build it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalibrationCommand {
    /// `19 01`: start measuring keys.
    Start,
    /// `19 00`: stop and save what was measured. Unplugging before this discards it.
    Stop,
}

/// What an active host needs to answer: the master copy and the version it echoes. A screen upload lives here
/// too, so deactivating or halting ends it with the session.
#[derive(Debug)]
struct Session {
    profile: Profile,
    firmware: FirmwareVersion,
    screen: Option<Upload>,
}

/// Host side of the HM80 configuration protocol, as a state machine with no I/O: feed it packets from the
/// keyboard, write back the packet it returns.
///
/// Safety model. The keyboard starts a firmware update when the version in the host's hello differs from
/// its own, and it overwrites its per-key settings with the host's when the layer CRCs differ. So a host:
///
/// - starts in [`Mode::Listen`], where it parses everything and never produces a reply;
/// - only enters [`Mode::Active`] on an explicit [`Host::activate`], after several consistent heartbeats
///   from the expected model, and then always echoes the keyboard's own firmware version;
/// - never answers firmware requests, and stops answering anything once one is seen or once the
///   keyboard's reported identity changes.
///
/// A `Host` covers one connection. Create a new one when the port is reopened.
#[derive(Debug, Default)]
pub struct Host {
    session: Option<Session>,
    halt: Option<HaltReason>,
    identity: Option<Identity>,
    heartbeats: u64,
    stable_heartbeats: u32,
    firmware_requests: u64,
    pulled: u64,
    state_rev: u64,
    lighting: [Option<[u8; LIGHTING_SIZE]>; LAYERS],
    globals: Option<[u8; GLOBALS_SIZE]>,
    realtime: Option<Realtime>,
    calibration: BTreeMap<u8, CalibrationEntry>,
    just_calibrated: BTreeSet<u8>,
}

fn i16_at(p: &Packet, offset: usize) -> i16 {
    i16::from_le_bytes([p[offset], p[offset + 1]]).clamp(-100, 4200)
}

impl Host {
    /// A host for a freshly opened connection, in listen mode.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the host answers the keyboard.
    #[must_use]
    pub fn mode(&self) -> Mode {
        if self.session.is_some() {
            Mode::Active
        } else {
            Mode::Listen
        }
    }

    /// Why the host stopped answering, if it did.
    #[must_use]
    pub fn halt(&self) -> Option<HaltReason> {
        self.halt
    }

    /// Model and firmware from the latest heartbeat.
    #[must_use]
    pub fn identity(&self) -> Option<Identity> {
        self.identity
    }

    /// Heartbeats received on this connection.
    #[must_use]
    pub fn heartbeats(&self) -> u64 {
        self.heartbeats
    }

    /// Consecutive heartbeats reporting the current identity.
    #[must_use]
    pub fn stable_heartbeats(&self) -> u32 {
        self.stable_heartbeats
    }

    /// Firmware image or chunk requests seen on this connection. None of them was answered.
    #[must_use]
    pub fn firmware_requests(&self) -> u64 {
        self.firmware_requests
    }

    /// Per-key records the keyboard downloaded from the host.
    #[must_use]
    pub fn pulled(&self) -> u64 {
        self.pulled
    }

    /// Bumps whenever the keyboard pushes lighting or global settings.
    #[must_use]
    pub fn state_rev(&self) -> u64 {
        self.state_rev
    }

    /// Per-layer lighting structs as the keyboard pushed them, `None` until received.
    #[must_use]
    pub fn lighting(&self) -> &[Option<[u8; LIGHTING_SIZE]>; LAYERS] {
        &self.lighting
    }

    /// The global settings block as the keyboard pushed it, `None` until received.
    #[must_use]
    pub fn globals(&self) -> Option<&[u8; GLOBALS_SIZE]> {
        self.globals.as_ref()
    }

    /// Whether the keyboard has pushed all of its lighting and global state.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.globals.is_some() && self.lighting.iter().all(Option::is_some)
    }

    /// Travel of the key that moved last, if any key is moving.
    #[must_use]
    pub fn realtime(&self) -> Option<Realtime> {
        self.realtime
    }

    /// Calibration entries reported so far, by key index.
    #[must_use]
    pub fn calibration(&self) -> &BTreeMap<u8, CalibrationEntry> {
        &self.calibration
    }

    /// Keys the keyboard reported one at a time (it just measured them) since the last call; empties the set.
    pub fn take_just_calibrated(&mut self) -> BTreeSet<u8> {
        std::mem::take(&mut self.just_calibrated)
    }

    /// The master copy the host answers from, while active.
    #[must_use]
    pub fn profile(&self) -> Option<&Profile> {
        self.session.as_ref().map(|s| &s.profile)
    }

    /// Why [`Host::activate`] would refuse right now.
    #[must_use]
    pub fn activation_blocker(&self) -> Option<ActivationBlocker> {
        if let Some(reason) = self.halt {
            return Some(ActivationBlocker::Halted(reason));
        }
        match self.identity {
            None => Some(ActivationBlocker::NoHeartbeat),
            Some(Identity { model, .. }) if model != MODEL => Some(ActivationBlocker::WrongModel(model)),
            Some(_) if self.stable_heartbeats < MIN_STABLE_HEARTBEATS => Some(ActivationBlocker::Unstable),
            Some(_) => None,
        }
    }

    /// Start answering the keyboard with `profile` as the master copy of the per-key settings.
    /// The keyboard will download every layer whose CRC differs from the profile's.
    ///
    /// # Errors
    /// If the keyboard has not identified itself consistently as an HM80, or the host halted.
    pub fn activate(&mut self, profile: Profile) -> Result<(), ActivationBlocker> {
        if let Some(blocker) = self.activation_blocker() {
            return Err(blocker);
        }
        let Some(Identity { firmware, .. }) = self.identity else {
            return Err(ActivationBlocker::NoHeartbeat);
        };
        self.session = Some(Session { profile, firmware, screen: None });
        Ok(())
    }

    /// Stop answering. The keyboard keeps working on its stored settings.
    pub fn deactivate(&mut self) {
        self.session = None;
    }

    /// Replace the master copy. The keyboard picks up the difference on its next heartbeat.
    /// Returns `false`, and drops the profile, if the host is not active.
    pub fn set_profile(&mut self, profile: Profile) -> bool {
        match &mut self.session {
            Some(session) => {
                session.profile = profile;
                true
            }
            None => false,
        }
    }

    /// Record a lighting struct the host is about to write, so [`Host::lighting_packets`] carries it.
    /// Ignored for a layer that does not exist.
    pub fn set_lighting(&mut self, layer: usize, lighting: [u8; LIGHTING_SIZE]) {
        if let Some(slot) = self.lighting.get_mut(layer) {
            *slot = Some(lighting);
        }
    }

    /// Record the global settings block the host is about to write, so [`Host::globals_packet`] carries it.
    pub fn set_globals(&mut self, globals: [u8; GLOBALS_SIZE]) {
        self.globals = Some(globals);
    }

    /// All six lighting structs, the way the official app sends any lighting change.
    /// `None` unless the host is active and the keyboard has pushed every layer's.
    #[must_use]
    pub fn lighting_packets(&self) -> Option<[Packet; LAYERS]> {
        self.session.as_ref()?;
        let mut packets = [[0; crate::PACKET_SIZE]; LAYERS];
        for (layer, (packet, lighting)) in (0u8..).zip(packets.iter_mut().zip(&self.lighting)) {
            let mut body = [0; 2 + LIGHTING_SIZE];
            body[0] = cmd::LIGHTING;
            body[1] = layer;
            body[2..].copy_from_slice(lighting.as_ref()?);
            *packet = pkt(&body);
        }
        Some(packets)
    }

    /// The global settings block as a packet. `None` unless the host is active and the keyboard has pushed it.
    #[must_use]
    pub fn globals_packet(&self) -> Option<Packet> {
        self.session.as_ref()?;
        let mut body = [0; 1 + GLOBALS_SIZE];
        body[0] = cmd::GLOBALS;
        body[1..].copy_from_slice(self.globals.as_ref()?);
        Some(pkt(&body))
    }

    /// Start or stop calibration. `None` unless the host is active (so never while listening or halted).
    #[must_use]
    pub fn calibration_packet(&self, command: CalibrationCommand) -> Option<Packet> {
        self.session.as_ref()?;
        // Reference `gui.py:638`: `pkt(b'' if on else b' ')`.
        let arg = match command {
            CalibrationCommand::Start => 1,
            CalibrationCommand::Stop => 0,
        };
        Some(pkt(&[cmd::CALIBRATION, arg]))
    }

    /// Start or cancel a screen upload. `None` unless the host is active (so never while listening or halted); a
    /// start is also refused while another upload runs, and a cancel sends nothing unless one runs.
    pub fn screen_packet(&mut self, command: ScreenCommand) -> Option<Packet> {
        let session = self.session.as_mut()?;
        match command {
            ScreenCommand::Start(file) => {
                if session.screen.as_ref().is_some_and(|u| u.progress().state.running()) {
                    return None;
                }
                let (upload, packet) = Upload::start(file);
                session.screen = Some(upload);
                Some(packet)
            }
            ScreenCommand::Cancel => session.screen.as_mut()?.cancel(),
        }
    }

    /// The screen upload of this session, running or finished; `None` if there was none or the session ended.
    #[must_use]
    pub fn screen_upload(&self) -> Option<&ScreenProgress> {
        self.session.as_ref()?.screen.as_ref().map(Upload::progress)
    }

    /// Process one packet from the keyboard. Returns the packet to write back, always `None` in listen mode.
    pub fn handle(&mut self, p: &Packet) -> Option<Packet> {
        match p[0] {
            cmd::FIRMWARE_REQUEST | cmd::FIRMWARE_CHUNK => {
                self.firmware_requests += 1;
                self.stop(HaltReason::FirmwareRequest);
                None
            }
            cmd::HEARTBEAT => self.on_heartbeat(p),
            cmd::PULL_RECORD => {
                let (layer, key) = (p[1], p[2]);
                if usize::from(key) >= SLOTS {
                    return None;
                }
                let record = self.session.as_ref()?.profile.record(layer.into(), key.into()).ok()?;
                self.pulled += 1;
                let mut body = [0; 3 + crate::RECORD_SIZE];
                body[..3].copy_from_slice(&[cmd::PULL_RECORD, layer, key]);
                body[3..].copy_from_slice(&record);
                Some(pkt(&body))
            }
            cmd::LIGHTING => {
                if let Some(slot) = self.lighting.get_mut(usize::from(p[1])) {
                    *slot = Some(array(&p[2..]));
                    self.state_rev += 1;
                }
                None
            }
            cmd::GLOBALS => {
                self.globals = Some(array(&p[1..]));
                self.state_rev += 1;
                None
            }
            cmd::CALIBRATION => {
                self.on_calibration(p);
                None
            }
            // Ignored unless an upload runs in an active session (`protocol.py:415-416`).
            cmd::SCREEN => self.session.as_mut()?.screen.as_mut()?.handle(p),
            _ => None,
        }
    }

    fn stop(&mut self, reason: HaltReason) {
        self.halt = Some(reason);
        self.session = None;
    }

    fn on_heartbeat(&mut self, p: &Packet) -> Option<Packet> {
        let identity = Identity { model: [p[1], p[2], p[3], p[4]], firmware: FirmwareVersion([p[6], p[7], p[8]]) };
        self.heartbeats += 1;
        if self.identity == Some(identity) {
            self.stable_heartbeats = self.stable_heartbeats.saturating_add(1);
        } else {
            self.identity = Some(identity);
            self.stable_heartbeats = 1;
        }
        if let Some(session) = &self.session {
            if identity.model != MODEL || identity.firmware != session.firmware {
                // A stray packet, or the keyboard really changed. Either way, echoing a version is no longer safe.
                self.stop(HaltReason::IdentityChanged);
                return None;
            }
        }
        let key = p[10];
        self.realtime = (usize::from(key) < NKEYS).then(|| Realtime {
            key,
            triggered: p[11] != 0,
            depth_um: i16_at(p, 12),
            release_at_um: i16_at(p, 14),
            deepest_um: i16_at(p, 16),
        });
        self.session.as_ref().map(Self::hello)
    }

    /// The heartbeat reply: the keyboard's own firmware version and a CRC-32 per layer.
    fn hello(session: &Session) -> Packet {
        let mut body = [0; 1 + 3 + LAYERS * 4 + 1];
        body[0] = cmd::HEARTBEAT;
        body[1..4].copy_from_slice(&session.firmware.0);
        for (chunk, crc) in body[4..].as_chunks_mut::<4>().0.iter_mut().zip(session.profile.crcs()) {
            chunk.copy_from_slice(&crc.to_le_bytes());
        }
        // The last byte flags the official app's calibration page; left at 0.
        pkt(&body)
    }

    /// Whole calibration table, five keys a packet; `0xFE` in byte 7 marks a single key that was just calibrated.
    fn on_calibration(&mut self, p: &Packet) {
        let single = p[7] == 0xfe;
        let entries = if single { 1 } else { 5 };
        for entry in p[1..].as_chunks::<6>().0.iter().take(entries) {
            let key = entry[0];
            if usize::from(key) < NKEYS {
                let (rest, bottom) =
                    (u16::from_le_bytes([entry[2], entry[3]]), u16::from_le_bytes([entry[4], entry[5]]));
                self.calibration.insert(key, CalibrationEntry { status: entry[1], rest, bottom });
                if single {
                    self.just_calibrated.insert(key);
                }
            }
        }
    }
}
