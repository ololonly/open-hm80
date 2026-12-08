//! Host side of the configuration protocol of the `SikaKeyb` / HEMU Castle HM80 keyboard
//! (USB `c019:1234`, model `m14a`).
//!
//! The crate does no I/O. Feed [`PacketReader`] the bytes read from the keyboard's serial port, hand each
//! packet to [`Host::handle`], and write back whatever it returns.
//!
//! Two properties of the keyboard shape the API:
//!
//! 1. It compares the firmware version in the host's hello with its own. On a mismatch it demands a firmware
//!    image, stops typing and replugs itself until it gets one.
//! 2. It never reports its per-key settings. The host sends a CRC-32 per layer and the keyboard downloads
//!    every layer that differs, so the host's [`Profile`] overwrites the keyboard.
//!
//! [`Host`] therefore starts in listen mode, where it cannot produce a reply, and only answers after an
//! explicit [`Host::activate`]. It always echoes the keyboard's own firmware version and never answers a
//! firmware request.
//!
//! The protocol was reverse engineered by bvlthvzvr in
//! [HM80Driver](https://github.com/bvlthvzvr/HM80Driver) (MIT); this crate is tested against vectors
//! produced by that implementation.

mod binding;
mod constants;
mod globals;
mod host;
mod packet;
mod profile;
mod screen;

pub use binding::{
    Action, ActionGroup, BindingProblem, KeyBinding, KeyMode, ModeSpec, CATALOG, COUNT_RANGE, MODES, TIME_RANGE,
};
pub use constants::{
    cmd, FirmwareVersion, BROKEN_FIRMWARE, FN_LAYER, GLOBALS_SIZE, KNOWN_FIRMWARE, LAYERS, LIGHTING_SIZE, MODEL, NKEYS,
    PACKET_BODY_SIZE, PACKET_SIZE, PROFILE_SIZE, RECORD_SIZE, SLOTS, USB_PRODUCT_ID, USB_VENDOR_ID,
};
pub use globals::{socd_pairs, GlobalEdit, GlobalsProblem, AUTO_OFF_MAX, SOCD_LAYERS, SOCD_PAIRS};
pub use host::{
    ActivationBlocker, CalibrationCommand, CalibrationEntry, HaltReason, Host, Identity, Mode, Realtime,
    MIN_STABLE_HEARTBEATS,
};
pub use packet::{checksum, pkt, Packet, PacketReader};
pub use profile::{Actuation, ActuationProblem, Field, Profile, ProfileError};
pub use screen::{
    screen_file, ScreenCommand, ScreenFile, ScreenProblem, ScreenProgress, ScreenUploadState, SCREEN_CHUNK_MAX,
    SCREEN_HEIGHT, SCREEN_MAX_FRAMES, SCREEN_WIDTH,
};
