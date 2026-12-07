use std::fmt;

/// USB vendor id of the keyboard's serial interface.
pub const USB_VENDOR_ID: u16 = 0xc019;
/// USB product id of the keyboard's serial interface.
pub const USB_PRODUCT_ID: u16 = 0x1234;

/// The only model this crate talks to, as the keyboard reports it in every heartbeat.
pub const MODEL: [u8; 4] = *b"m14a";

/// Every packet is this long, in both directions.
pub const PACKET_SIZE: usize = 32;
/// Bytes of a packet before the checksum.
pub const PACKET_BODY_SIZE: usize = PACKET_SIZE - 1;

/// Layers of per-key settings. The last one is the Fn layer.
pub const LAYERS: usize = 6;
/// Record slots per layer in the profile. Only the first [`NKEYS`] are real keys.
pub const SLOTS: usize = 110;
/// Bytes in one per-key record.
pub const RECORD_SIZE: usize = 18;
/// Physical keys (the space bar counts three times: it has three sensors).
pub const NKEYS: usize = 84;
/// The layer the keyboard is on while Fn is held.
pub const FN_LAYER: usize = LAYERS - 1;

/// Size of the host state struct stored, compressed, in `.hmc` files.
pub const PROFILE_SIZE: usize = 0xbdf4;
/// Bytes in the global settings block.
pub const GLOBALS_SIZE: usize = 21;
/// Bytes in one layer's lighting struct.
pub const LIGHTING_SIZE: usize = 5;

pub(crate) const OFF_NAMES: usize = 0x16;
pub(crate) const NAME_LEN: usize = 0x3d;
pub(crate) const OFF_GLOBALS: usize = 0x137d;
pub(crate) const OFF_LIGHTING: usize = 0x1392;
pub(crate) const OFF_KEYS: usize = 0x13b0;

/// Packet commands (the first byte of a packet), named by what they carry.
pub mod cmd {
    /// Keyboard to host: heartbeat, about 33 a second. Host to keyboard: hello with version and layer CRCs.
    pub const HEARTBEAT: u8 = 0x01;
    /// The keyboard asks for a firmware image. Never answered by this crate.
    pub const FIRMWARE_REQUEST: u8 = 0x14;
    /// The keyboard asks for a firmware chunk. Never answered by this crate.
    pub const FIRMWARE_CHUNK: u8 = 0x15;
    /// Per-layer lighting struct, pushed by the keyboard on connect and written back by the host.
    pub const LIGHTING: u8 = 0x16;
    /// Global settings block, pushed by the keyboard on connect and written back by the host.
    pub const GLOBALS: u8 = 0x17;
    /// The keyboard pulls one per-key record of a layer whose CRC differs from the host's.
    pub const PULL_RECORD: u8 = 0x18;
    /// Calibration table.
    pub const CALIBRATION: u8 = 0x19;
    /// Screen image upload.
    pub const SCREEN: u8 = 0x1d;

    /// Whether `command` is one the keyboard is known to send. Used to realign a broken stream.
    #[must_use]
    pub const fn is_known(command: u8) -> bool {
        matches!(
            command,
            HEARTBEAT | FIRMWARE_REQUEST | FIRMWARE_CHUNK | LIGHTING | GLOBALS | PULL_RECORD | CALIBRATION | SCREEN
        )
    }
}

/// A firmware version as the keyboard reports it: three bytes, shown as `2.5.9`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FirmwareVersion(pub [u8; 3]);

/// Versions the reference implementation was verified against on real hardware
/// (2.5.4 and 2.5.6 differ from their neighbours only in the version digits).
pub const KNOWN_FIRMWARE: [FirmwareVersion; 6] = [
    FirmwareVersion([2, 5, 3]),
    FirmwareVersion([2, 5, 4]),
    FirmwareVersion([2, 5, 5]),
    FirmwareVersion([2, 5, 6]),
    FirmwareVersion([2, 5, 7]),
    FirmwareVersion([2, 5, 9]),
];

/// A build the reference author found broken: no key presses registered, lighting effects gone.
pub const BROKEN_FIRMWARE: FirmwareVersion = FirmwareVersion([2, 5, 8]);

impl FirmwareVersion {
    /// Whether the protocol was verified against this version.
    #[must_use]
    pub fn is_known(self) -> bool {
        KNOWN_FIRMWARE.contains(&self)
    }

    /// Whether this is the build reported as broken.
    #[must_use]
    pub fn is_broken(self) -> bool {
        self == BROKEN_FIRMWARE
    }
}

impl fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}
