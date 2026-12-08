use std::fmt;
use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::binding::{Action, BindingProblem, KeyBinding, KeyMode, JITTER};
use crate::constants::{
    FN_LAYER, GLOBALS_SIZE, LAYERS, LIGHTING_SIZE, NAME_LEN, NKEYS, OFF_GLOBALS, OFF_KEYS, OFF_LIGHTING, OFF_NAMES,
    PROFILE_SIZE, RECORD_SIZE, SLOTS,
};
use crate::globals::{socd_pairs, GlobalEdit, GlobalsProblem};
use crate::packet::array;

/// First byte of the state struct of an HM80 profile.
const FORMAT_MARKER: u8 = 3;

/// A numeric field of a per-key record. Distances are in 0.01 mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Full travel of the switch as calibrated. Calibration data, not a setting.
    Travel,
    /// Dead zone at the top before the first actuation.
    Init,
    /// How far the key must go down to trigger (rapid trigger press distance).
    Press,
    /// How far the key must come up to release (rapid trigger reset distance).
    Release,
    /// Key mode: 0 plain, 1 press/release, 2 tap/hold, 3 N rapid fire, 4 rapid fire, 6 light/heavy.
    Mode,
    /// Repeat count of the rapid fire modes.
    Count,
    /// Timing of the tap/hold and rapid fire modes.
    Time,
}

impl Field {
    /// Offset inside the record and width in bytes (1 or 2, little-endian).
    const fn layout(self) -> (usize, usize) {
        match self {
            Self::Travel => (0, 2),
            Self::Init => (2, 1),
            Self::Press => (3, 2),
            Self::Release => (5, 2),
            Self::Mode => (7, 1),
            Self::Count => (14, 2),
            Self::Time => (16, 2),
        }
    }

    /// Largest value the field can hold.
    #[must_use]
    pub const fn max(self) -> u16 {
        if self.layout().1 == 1 {
            u8::MAX as u16
        } else {
            u16::MAX
        }
    }
}

/// Why a profile could not be read or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    /// The file is too short to be a `.hmc` profile.
    TooShort,
    /// The file is not a qCompress'd stream.
    NotCompressed,
    /// The file decompresses, but not to an HM80 (m14) profile.
    WrongFormat,
    /// There is no such layer.
    NoSuchLayer(usize),
    /// There is no such record in the per-key table.
    NoSuchRecord {
        /// Requested layer.
        layer: usize,
        /// Requested key slot.
        key: usize,
    },
    /// The value does not fit the field.
    ValueOutOfRange {
        /// The field being set.
        field: Field,
        /// The rejected value.
        value: u16,
    },
    /// The key binding cannot be written.
    Binding(BindingProblem),
    /// The global settings edit is refused.
    Globals(GlobalsProblem),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => f.write_str("the file is too short to be a profile"),
            Self::NotCompressed => f.write_str("the file is not a compressed .hmc profile"),
            Self::WrongFormat => f.write_str("this is not an HM80 (m14) profile"),
            Self::NoSuchLayer(layer) => write!(f, "there is no layer {layer}"),
            Self::NoSuchRecord { layer, key } => write!(f, "there is no record for layer {layer}, key {key}"),
            Self::ValueOutOfRange { field, value } => {
                write!(f, "{value} does not fit {field:?} (max {})", field.max())
            }
            Self::Binding(problem) => write!(f, "the key binding cannot be written: {problem:?}"),
            Self::Globals(problem) => write!(f, "the global setting cannot be changed: {problem:?}"),
        }
    }
}

impl std::error::Error for ProfileError {}

/// Actuation settings of one key, in 0.01 mm.
///
/// A key triggers once it is pressed past `init + press`. After that it works as a rapid trigger: it
/// triggers again each time it goes down by `press` and releases when it comes up by `release`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actuation {
    /// Dead zone at the top of the stroke.
    pub init: u8,
    /// Travel down that triggers the key.
    pub press: u16,
    /// Travel up that releases it.
    pub release: u16,
}

/// Why actuation values cannot be used on a key. The limits are the reference implementation's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActuationProblem {
    /// `press` or `release` is under 0.01 mm, or the first actuation is under 0.10 mm.
    TooShallow,
    /// The first actuation point lies deeper than the key can travel.
    TriggerBeyondTravel {
        /// `init + press`.
        depth: u16,
        /// Travel of the key.
        travel: u16,
    },
    /// The reset distance is longer than the key can travel.
    ResetBeyondTravel {
        /// The reset distance.
        release: u16,
        /// Travel of the key.
        travel: u16,
    },
}

impl Actuation {
    /// Check the values against a key's full travel (0.01 mm).
    ///
    /// # Errors
    /// The first limit the values break.
    pub fn check(self, travel: u16) -> Result<(), ActuationProblem> {
        let depth = u16::from(self.init).saturating_add(self.press);
        if self.press < 1 || self.release < 1 || depth < 10 {
            Err(ActuationProblem::TooShallow)
        } else if depth > travel {
            Err(ActuationProblem::TriggerBeyondTravel { depth, travel })
        } else if self.release > travel {
            Err(ActuationProblem::ResetBeyondTravel { release: self.release, travel })
        } else {
            Ok(())
        }
    }
}

/// The host-side state struct of the HM80, in the same `.hmc` format as the official Windows app, so
/// profiles move both ways.
///
/// The keyboard never reports its per-key settings. The host keeps the master copy and tells the keyboard a
/// CRC-32 of each layer; the keyboard then downloads every record of a layer whose CRC differs. Whatever
/// profile is active when the host starts answering heartbeats therefore overwrites the keyboard.
#[derive(Clone, PartialEq, Eq)]
pub struct Profile {
    raw: Box<[u8]>,
}

impl fmt::Debug for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Profile").field("crcs", &self.crcs()).finish_non_exhaustive()
    }
}

impl Profile {
    /// Parse a `.hmc` file (Qt qCompress: big-endian uncompressed size, then a zlib stream).
    ///
    /// # Errors
    /// If the file is not an HM80 profile.
    pub fn from_hmc(hmc: &[u8]) -> Result<Self, ProfileError> {
        let (size, body) = hmc.split_first_chunk::<4>().ok_or(ProfileError::TooShort)?;
        if body.len() < 2 {
            return Err(ProfileError::TooShort);
        }
        let mut raw = Vec::with_capacity(PROFILE_SIZE);
        // Read one byte past the expected size, so an oversized stream is detected without inflating it all.
        ZlibDecoder::new(body)
            .take(PROFILE_SIZE as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|_| ProfileError::NotCompressed)?;
        let declared = usize::try_from(u32::from_be_bytes(*size)).unwrap_or(usize::MAX);
        if declared != PROFILE_SIZE || raw.len() != PROFILE_SIZE || raw[0] != FORMAT_MARKER {
            return Err(ProfileError::WrongFormat);
        }
        Ok(Self { raw: raw.into_boxed_slice() })
    }

    /// Serialize to the `.hmc` format.
    ///
    /// # Panics
    /// Never in practice: compressing into memory cannot fail.
    #[must_use]
    pub fn to_hmc(&self) -> Vec<u8> {
        let size = u32::try_from(PROFILE_SIZE).expect("the profile size fits 32 bits");
        let mut encoder = ZlibEncoder::new(size.to_be_bytes().to_vec(), Compression::default());
        encoder.write_all(&self.raw).expect("writing to a Vec cannot fail");
        encoder.finish().expect("writing to a Vec cannot fail")
    }

    /// The raw state struct.
    #[must_use]
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    fn record_offset(layer: usize, key: usize) -> Result<usize, ProfileError> {
        if layer < LAYERS && key < SLOTS {
            Ok(OFF_KEYS + (layer * SLOTS + key) * RECORD_SIZE)
        } else {
            Err(ProfileError::NoSuchRecord { layer, key })
        }
    }

    fn check_layer(layer: usize) -> Result<(), ProfileError> {
        if layer < LAYERS {
            Ok(())
        } else {
            Err(ProfileError::NoSuchLayer(layer))
        }
    }

    /// One 18-byte per-key record.
    ///
    /// # Errors
    /// If the layer or key slot does not exist.
    pub fn record(&self, layer: usize, key: usize) -> Result<[u8; RECORD_SIZE], ProfileError> {
        let o = Self::record_offset(layer, key)?;
        Ok(array(&self.raw[o..]))
    }

    /// Read a numeric field of a record.
    ///
    /// # Errors
    /// If the layer or key slot does not exist.
    pub fn get(&self, layer: usize, key: usize, field: Field) -> Result<u16, ProfileError> {
        let (offset, width) = field.layout();
        let o = Self::record_offset(layer, key)? + offset;
        Ok(if width == 1 { u16::from(self.raw[o]) } else { u16::from_le_bytes([self.raw[o], self.raw[o + 1]]) })
    }

    /// Write a numeric field of a record.
    ///
    /// # Errors
    /// If the layer or key slot does not exist, or the value does not fit the field.
    pub fn set(&mut self, layer: usize, key: usize, field: Field, value: u16) -> Result<(), ProfileError> {
        let (offset, width) = field.layout();
        let o = Self::record_offset(layer, key)? + offset;
        let [low, high] = value.to_le_bytes();
        if width == 1 && high != 0 {
            return Err(ProfileError::ValueOutOfRange { field, value });
        }
        self.raw[o] = low;
        if width == 2 {
            self.raw[o + 1] = high;
        }
        Ok(())
    }

    /// Actuation settings of a key.
    ///
    /// # Errors
    /// If the layer or key slot does not exist.
    pub fn actuation(&self, layer: usize, key: usize) -> Result<Actuation, ProfileError> {
        let o = Self::record_offset(layer, key)?;
        Ok(Actuation {
            init: self.raw[o + Field::Init.layout().0],
            press: self.get(layer, key, Field::Press)?,
            release: self.get(layer, key, Field::Release)?,
        })
    }

    /// The two 3-byte action fields of a record, `[type][code][extra]`: what the key sends, and the second
    /// action some key modes use.
    ///
    /// # Errors
    /// If the layer or key slot does not exist.
    pub fn actions(&self, layer: usize, key: usize) -> Result<[[u8; 3]; 2], ProfileError> {
        let o = Self::record_offset(layer, key)?;
        Ok([array(&self.raw[o + 8..]), array(&self.raw[o + 11..])])
    }

    /// Store actuation settings of a key. The values are not checked against the key's travel:
    /// see [`Actuation::check`].
    ///
    /// # Errors
    /// If the layer or key slot does not exist.
    pub fn set_actuation(&mut self, layer: usize, key: usize, values: Actuation) -> Result<(), ProfileError> {
        self.set(layer, key, Field::Init, u16::from(values.init))?;
        self.set(layer, key, Field::Press, values.press)?;
        self.set(layer, key, Field::Release, values.release)
    }

    /// What a key does: its mode, actions, count and time, exactly as stored.
    ///
    /// # Errors
    /// If the layer or key slot does not exist.
    pub fn binding(&self, layer: usize, key: usize) -> Result<KeyBinding, ProfileError> {
        let [action, action2] = self.actions(layer, key)?;
        let time = self.get(layer, key, Field::Time)?;
        Ok(KeyBinding {
            mode: KeyMode::from(self.raw[Self::record_offset(layer, key)? + Field::Mode.layout().0]),
            action: Action(action),
            action2: Action(action2),
            count: self.get(layer, key, Field::Count)?,
            time: time & !JITTER,
            jitter: time & JITTER != 0,
        })
    }

    /// Store what a key does, after [`KeyBinding::check`].
    ///
    /// # Errors
    /// If the layer or key slot does not exist, or the binding breaks a rule of [`KeyBinding::check`].
    pub fn set_binding(&mut self, layer: usize, key: usize, binding: KeyBinding) -> Result<(), ProfileError> {
        let o = Self::record_offset(layer, key)?;
        binding.check().map_err(ProfileError::Binding)?;
        self.raw[o + Field::Mode.layout().0] = binding.mode.into();
        self.raw[o + 8..o + 11].copy_from_slice(&binding.action.0);
        self.raw[o + 11..o + 14].copy_from_slice(&binding.action2.0);
        self.set(layer, key, Field::Count, binding.count)?;
        self.set(layer, key, Field::Time, binding.time | if binding.jitter { JITTER } else { 0 })
    }

    /// For each of layers 0-4, whether a key on it still holds Fn ([`Action::FN`] in Press mode), so the Fn layer
    /// can be reached from it.
    #[must_use]
    pub fn fn_reachable(&self) -> [bool; FN_LAYER] {
        std::array::from_fn(|layer| {
            (0..NKEYS)
                .any(|key| self.binding(layer, key).is_ok_and(|b| b.mode == KeyMode::Press && b.action == Action::FN))
        })
    }

    /// CRC-32 of each layer's 84 real key records: what the hello packet carries.
    #[must_use]
    pub fn crcs(&self) -> [u32; LAYERS] {
        std::array::from_fn(|layer| {
            let start = OFF_KEYS + layer * SLOTS * RECORD_SIZE;
            crc32fast::hash(&self.raw[start..start + NKEYS * RECORD_SIZE])
        })
    }

    /// A layer's name, or `Layer N` if it has none.
    ///
    /// # Errors
    /// If the layer does not exist.
    pub fn name(&self, layer: usize) -> Result<String, ProfileError> {
        Self::check_layer(layer)?;
        let o = OFF_NAMES + layer * NAME_LEN;
        let field = &self.raw[o..o + NAME_LEN];
        let end = field.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        let name = String::from_utf8_lossy(&field[..end]);
        Ok(if name.is_empty() { format!("Layer {}", layer + 1) } else { name.into_owned() })
    }

    /// Store a layer's name: UTF-8, null-terminated, cut to fit without splitting a character.
    ///
    /// # Errors
    /// If the layer does not exist.
    pub fn set_name(&mut self, layer: usize, name: &str) -> Result<(), ProfileError> {
        Self::check_layer(layer)?;
        let mut end = name.len().min(NAME_LEN - 1);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        let o = OFF_NAMES + layer * NAME_LEN;
        self.raw[o..o + NAME_LEN].fill(0);
        self.raw[o..o + end].copy_from_slice(&name.as_bytes()[..end]);
        Ok(())
    }

    /// Lighting struct of a layer: `[effect bits][hue][saturation][brightness][speed]`.
    ///
    /// # Errors
    /// If the layer does not exist.
    pub fn lighting(&self, layer: usize) -> Result<[u8; LIGHTING_SIZE], ProfileError> {
        Self::check_layer(layer)?;
        let o = OFF_LIGHTING + layer * LIGHTING_SIZE;
        Ok(array(&self.raw[o..]))
    }

    /// Store the lighting struct of a layer.
    ///
    /// # Errors
    /// If the layer does not exist.
    pub fn set_lighting(&mut self, layer: usize, lighting: [u8; LIGHTING_SIZE]) -> Result<(), ProfileError> {
        Self::check_layer(layer)?;
        let o = OFF_LIGHTING + layer * LIGHTING_SIZE;
        self.raw[o..o + LIGHTING_SIZE].copy_from_slice(&lighting);
        Ok(())
    }

    /// The global settings block.
    #[must_use]
    pub fn globals(&self) -> [u8; GLOBALS_SIZE] {
        array(&self.raw[OFF_GLOBALS..])
    }

    /// Store the global settings block.
    pub fn set_globals(&mut self, globals: [u8; GLOBALS_SIZE]) {
        self.raw[OFF_GLOBALS..OFF_GLOBALS + GLOBALS_SIZE].copy_from_slice(&globals);
    }

    /// SOCD pair `pair` of `layer`: two key indices, or `None` if the slot is unset.
    ///
    /// # Errors
    /// If the layer has no SOCD pairs or there is no such pair slot.
    pub fn socd_pair(&self, layer: usize, pair: usize) -> Result<Option<[usize; 2]>, ProfileError> {
        GlobalEdit::SocdPair { layer, pair, keys: None }.check().map_err(ProfileError::Globals)?;
        Ok(socd_pairs(&self.globals())[layer][pair].map(|keys| keys.map(usize::from)))
    }

    /// Set SOCD pair `pair` of `layer` to two keys, or clear it with `None`, through [`Profile::edit_globals`].
    ///
    /// # Errors
    /// See [`Profile::edit_globals`].
    pub fn set_socd_pair(&mut self, layer: usize, pair: usize, keys: Option<[usize; 2]>) -> Result<(), ProfileError> {
        self.edit_globals(GlobalEdit::SocdPair { layer, pair, keys })
    }

    /// Change one setting of the global block, after [`GlobalEdit::check`]. An SOCD pair also needs both keys to
    /// have the same travel on layer 0 and neither key to be in the layer's other pair, as in the reference.
    ///
    /// # Errors
    /// The first rule the edit breaks.
    pub fn edit_globals(&mut self, edit: GlobalEdit) -> Result<(), ProfileError> {
        edit.check().map_err(ProfileError::Globals)?;
        if let GlobalEdit::SocdPair { layer, pair, keys: Some([a, b]) } = edit {
            if self.get(0, a, Field::Travel)? != self.get(0, b, Field::Travel)? {
                return Err(ProfileError::Globals(GlobalsProblem::TravelDiffers));
            }
            if let Some(other) = self.socd_pair(layer, 1 - pair)? {
                if let Some(&key) = [a, b].iter().find(|k| other.contains(k)) {
                    return Err(ProfileError::Globals(GlobalsProblem::InOtherPair(key)));
                }
            }
        }
        let mut globals = self.globals();
        edit.apply(&mut globals);
        self.set_globals(globals);
        Ok(())
    }
}
