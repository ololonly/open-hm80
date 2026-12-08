use crate::constants::{FN_LAYER, LAYERS, NKEYS};
use crate::profile::ProfileError;

/// What a key sends: record bytes 8-10 (`action`) or 11-13 (`action2`), `[type][code][extra]`.
///
/// Holds any three bytes, so a profile made elsewhere reads back exactly as stored. Only the actions
/// [`Action::is_known`] accepts can be written through [`KeyBinding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Action(pub [u8; 3]);

impl Action {
    /// The key does nothing: `NO_ACTION`, the second action of a key without one (reference `gui.py:71`).
    pub const NONE: Self = Self([0, 0xff, 0xff]);
    /// The Fn function: while held, the keyboard is on the Fn layer (reference `protocol.py:91`).
    pub const FN: Self = Self([4, 0x11, 0xff]);

    /// Whether the reference offers this action, with `extra = 0xFF`: everything in the factory layout (keys
    /// are picked by pressing them, `gui.py:1099`, or restored, `gui.py:1022-1024`), the media keys
    /// (`gui.py:43-51`) and the function tiles (`protocol.py:100-105`), which add only layers L4 and L5 to the
    /// factory layout. All of them are named in `ACTIONS` (`protocol.py:84-94`). Mouse (type 1), "Open" (type
    /// 5), MIDI (type 6) and the layer, Hue and Flash codes the reference never offers are not known.
    #[must_use]
    pub fn is_known(self) -> bool {
        let [kind, code, extra] = self.0;
        extra == 0xff
            && (matches!((kind, code), (2, 1..=7) | (4, 5 | 6))
                || BASE_ACTIONS.iter().chain(&FN_ACTIONS).any(|&known| known == [kind, code]))
    }

    const fn does_nothing(self) -> bool {
        self.0[1] == 0xff
    }

    /// A short name for any stored action: `Nothing` if the key does nothing (code 0xFF), the [`CATALOG`] name of a
    /// known action, else its three bytes in hex.
    #[must_use]
    pub fn label(self) -> String {
        let [kind, code, extra] = self.0;
        if self.does_nothing() {
            return "Nothing".into();
        }
        CATALOG
            .iter()
            .filter(|group| group.kind == kind && extra == 0xff)
            .flat_map(|group| group.codes)
            .find(|&&(known, _)| known == code)
            .map_or_else(|| format!("{kind:02X} {code:02X} {extra:02X}"), |&(_, name)| name.into())
    }
}

/// Actions of one type (`extra = 0xFF`) the app offers to put on a key, with the reference's names
/// (`protocol.py:69-94`; the right-hand modifiers get an "R " prefix so every name is unique).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionGroup {
    /// What the group is called in the app.
    pub name: &'static str,
    /// The action type, byte 0.
    pub kind: u8,
    /// Each code, byte 1, and its name.
    pub codes: &'static [(u8, &'static str)],
}

impl ActionGroup {
    /// The group's actions with their names.
    pub fn actions(&self) -> impl Iterator<Item = (Action, &'static str)> + '_ {
        self.codes.iter().map(|&(code, name)| (Action([self.kind, code, 0xff]), name))
    }
}

/// Every action [`Action::is_known`] accepts, grouped and named, except the Fn layer's own Fn key (`04 FF`), which
/// only restoring a key writes. The tests check that the two sets stay the same.
#[rustfmt::skip]
pub const CATALOG: [ActionGroup; 7] = [
    ActionGroup {
        name: "Keys",
        kind: 0,
        codes: &[
            (0x04, "A"), (0x05, "B"), (0x06, "C"), (0x07, "D"), (0x08, "E"), (0x09, "F"), (0x0a, "G"), (0x0b, "H"),
            (0x0c, "I"), (0x0d, "J"), (0x0e, "K"), (0x0f, "L"), (0x10, "M"), (0x11, "N"), (0x12, "O"), (0x13, "P"),
            (0x14, "Q"), (0x15, "R"), (0x16, "S"), (0x17, "T"), (0x18, "U"), (0x19, "V"), (0x1a, "W"), (0x1b, "X"),
            (0x1c, "Y"), (0x1d, "Z"), (0x1e, "1"), (0x1f, "2"), (0x20, "3"), (0x21, "4"), (0x22, "5"), (0x23, "6"),
            (0x24, "7"), (0x25, "8"), (0x26, "9"), (0x27, "0"), (0x2d, "-"), (0x2e, "="), (0x2f, "["), (0x30, "]"),
            (0x31, "\\"), (0x33, ";"), (0x34, "'"), (0x35, "`"), (0x36, ","), (0x37, "."), (0x38, "/"),
            (0x29, "Esc"), (0x2b, "Tab"), (0x39, "Caps"), (0x2a, "Backspace"), (0x28, "Enter"), (0x2c, "Space"),
            (0x81, "Shift"), (0x80, "Ctrl"), (0x83, "Win"), (0x82, "Alt"), (0x85, "R Shift"), (0x84, "R Ctrl"),
            (0x86, "R Alt"), (0x3a, "F1"), (0x3b, "F2"), (0x3c, "F3"), (0x3d, "F4"), (0x3e, "F5"), (0x3f, "F6"),
            (0x40, "F7"), (0x41, "F8"), (0x42, "F9"), (0x43, "F10"), (0x44, "F11"), (0x45, "F12"), (0x46, "PrtSc"),
        ],
    },
    ActionGroup {
        name: "Navigation",
        kind: 0,
        codes: &[
            (0x49, "Insert"), (0x4c, "Delete"), (0x4a, "Home"), (0x4d, "End"), (0x4b, "PgUp"), (0x4e, "PgDn"),
            (0x47, "ScrLk"), (0x48, "Pause"), (0x52, "↑"), (0x51, "↓"), (0x50, "←"), (0x4f, "→"),
        ],
    },
    ActionGroup {
        name: "Media",
        kind: 2,
        codes: &[(1, "Vol−"), (2, "Vol+"), (6, "Mute"), (5, "Play"), (7, "Stop"), (3, "Prev"), (4, "Next")],
    },
    ActionGroup {
        name: "Lighting",
        kind: 3,
        codes: &[
            (11, "Light"), (1, "Mode−"), (2, "Mode+"), (9, "Bri−"), (10, "Bri+"), (3, "Speed−"), (4, "Speed+"),
            (7, "Sat−"), (8, "Sat+"), (14, "Bar−"), (15, "Bar+"), (12, "LED test"),
        ],
    },
    ActionGroup {
        name: "Layers",
        kind: 4,
        codes: &[(0x11, "Fn"), (2, "L1"), (3, "L2"), (4, "L3"), (5, "L4"), (6, "L5"), (0x16, "Win lock")],
    },
    ActionGroup { name: "Screen", kind: 7, codes: &[(0, "Page−"), (1, "Page+")] },
    ActionGroup { name: "Nothing", kind: 0, codes: &[(0xff, "Nothing")] },
];

/// Key mode, record byte 7. Named like the reference (`gui.py:56-69`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyMode {
    /// 0: an ordinary key.
    Press,
    /// 1: also presses the second action when let go, held for `time`.
    PressRelease,
    /// 2: a tap sends the action, holding longer than `time` sends the second action.
    ShortLong,
    /// 3: one press taps the action `count` times, `time` apart.
    NRapidFire,
    /// 4: while held, the action is tapped every `time`.
    RapidFire,
    /// 5: the official app's old "Cover" mode, one key cancelling another. Readable, never written: the
    /// official app no longer offers it (`gui.py:53-54`).
    Cover,
    /// 6: a slow press sends the action, a fast one the second action; `count` is the judge speed (`gui.py:54-55`).
    LightHeavy,
    /// Any other mode byte, as stored. Never written.
    Unknown(u8),
}

impl From<u8> for KeyMode {
    fn from(mode: u8) -> Self {
        match mode {
            0 => Self::Press,
            1 => Self::PressRelease,
            2 => Self::ShortLong,
            3 => Self::NRapidFire,
            4 => Self::RapidFire,
            5 => Self::Cover,
            6 => Self::LightHeavy,
            other => Self::Unknown(other),
        }
    }
}

impl From<KeyMode> for u8 {
    fn from(mode: KeyMode) -> Self {
        match mode {
            KeyMode::Press => 0,
            KeyMode::PressRelease => 1,
            KeyMode::ShortLong => 2,
            KeyMode::NRapidFire => 3,
            KeyMode::RapidFire => 4,
            KeyMode::Cover => 5,
            KeyMode::LightHeavy => 6,
            KeyMode::Unknown(other) => other,
        }
    }
}

/// A mode that can be set, as the reference presents it (`KEY_MODES` and `MODE_TAGS`, `gui.py:56-70`): what the
/// form calls the action, and the second action, count and time where the mode uses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSpec {
    /// The mode.
    pub mode: KeyMode,
    /// Its name.
    pub name: &'static str,
    /// What the drawn keyboard tags a key with this mode with; empty for Press.
    pub tag: &'static str,
    /// What the form calls the action.
    pub action: &'static str,
    /// What the form calls the second action, if the mode has one.
    pub action2: Option<&'static str>,
    /// What the form calls `count` (1-1000), if the mode uses it.
    pub count: Option<&'static str>,
    /// What the form calls `time` (5-5000 ms), if the mode uses it.
    pub time: Option<&'static str>,
    /// Whether the time may carry the jitter bit; the app sets it for exactly these modes.
    pub jitter: bool,
}

/// Every mode [`KeyBinding::check`] accepts, in the reference's order.
#[rustfmt::skip]
pub const MODES: [ModeSpec; 6] = [
    ModeSpec { mode: KeyMode::Press, name: "Press", tag: "", action: "Key", action2: None, count: None, time: None, jitter: false },
    ModeSpec { mode: KeyMode::PressRelease, name: "Press/Release", tag: "P/R", action: "Key", action2: Some("On release"), count: None, time: Some("Held for"), jitter: true },
    ModeSpec { mode: KeyMode::ShortLong, name: "Short/Long", tag: "S/L", action: "Tap", action2: Some("Hold"), count: None, time: Some("Hold after"), jitter: false },
    ModeSpec { mode: KeyMode::NRapidFire, name: "N Rapid fire", tag: "NRF", action: "Key", action2: None, count: Some("Taps"), time: Some("Every"), jitter: true },
    ModeSpec { mode: KeyMode::RapidFire, name: "Rapid fire", tag: "RF", action: "Key", action2: None, count: None, time: Some("Every"), jitter: true },
    ModeSpec { mode: KeyMode::LightHeavy, name: "Light/Heavy", tag: "L/H", action: "Light", action2: Some("Heavy"), count: Some("Judge speed"), time: None, jitter: false },
];

/// `count` of a mode that uses it (`gui.py:447`).
pub const COUNT_RANGE: std::ops::RangeInclusive<u16> = 1..=1000;
/// `time` in ms of a mode that uses it (`gui.py:448`).
pub const TIME_RANGE: std::ops::RangeInclusive<u16> = 5..=5000;

impl KeyMode {
    /// How the mode is set; `None` for modes that cannot be set.
    #[must_use]
    pub fn spec(self) -> Option<&'static ModeSpec> {
        MODES.iter().find(|spec| spec.mode == self)
    }

    /// The mode's name, also for modes that can only be shown.
    #[must_use]
    pub fn name(self) -> String {
        match (self, self.spec()) {
            (_, Some(spec)) => spec.name.into(),
            (Self::Unknown(mode), None) => format!("Unknown mode {mode}"),
            _ => "Cover (the official app's old per-key SOCD)".into(),
        }
    }

    /// A short tag for the drawn keyboard, empty for Press (`gui.py:70`).
    #[must_use]
    pub fn tag(self) -> &'static str {
        match (self, self.spec()) {
            (_, Some(spec)) => spec.tag,
            (Self::Cover, None) => "SOCD",
            _ => "?",
        }
    }
}

/// Bit 15 of the stored `time`: the firmware adds 1-5 ms at random to each wait (`protocol.py:34`).
pub(crate) const JITTER: u16 = 0x8000;

/// What a key does: record bytes 7-17. Reading keeps every stored value; [`KeyBinding::check`] decides what may
/// be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyBinding {
    /// The key mode.
    pub mode: KeyMode,
    /// What the key sends (key A of a mode).
    pub action: Action,
    /// The second action of modes that have one (key B), [`Action::NONE`] otherwise.
    pub action2: Action,
    /// Taps of N rapid fire, judge speed of light/heavy.
    pub count: u16,
    /// Timing of the modes that have one, in ms: bits 0-14 of the stored `time`.
    pub time: u16,
    /// Whether the firmware adds 1-5 ms at random to each wait: bit 15 of the stored `time`.
    pub jitter: bool,
}

/// Why a [`KeyBinding`] cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingProblem {
    /// Mode 5 ("Cover") or a mode byte the reference does not know.
    ModeNotSettable(KeyMode),
    /// An action the reference does not offer (see [`Action::is_known`]).
    UnknownAction(Action),
    /// A mode other than Press needs every key it uses picked, not "does nothing" (`gui.py:1124-1126`).
    MissingAction,
    /// The mode has no second key, so `action2` must be [`Action::NONE`] (`gui.py:1127`).
    UnusedSecondAction(Action),
    /// `count` outside 1-1000 in a mode that uses it (`gui.py:447`).
    CountOutOfRange(u16),
    /// `time` outside 5-5000 ms in a mode that uses it (`gui.py:448`), or too large for 15 bits in any mode.
    TimeOutOfRange(u16),
    /// Jitter on a mode the reference does not offer it for (`gui.py:56-69`, `1133-1135`).
    JitterUnsupported,
    /// A layer or Fn function (type 4) in a mode other than Press, as either action.
    ///
    /// This project's guard, not reference behaviour: the reference allows it, and what the firmware does with
    /// it is unknown.
    LayerFunctionWithMode,
}

impl KeyBinding {
    /// Check the binding against the modes and actions the reference offers.
    ///
    /// # Errors
    /// The first rule the binding breaks.
    pub fn check(self) -> Result<(), BindingProblem> {
        let spec = self.mode.spec().ok_or(BindingProblem::ModeNotSettable(self.mode))?;
        let (second, count, time, jitter) =
            (spec.action2.is_some(), spec.count.is_some(), spec.time.is_some(), spec.jitter);
        if let Some(unknown) = [self.action, self.action2].into_iter().find(|action| !action.is_known()) {
            return Err(BindingProblem::UnknownAction(unknown));
        }
        let press = self.mode == KeyMode::Press;
        if !press && (self.action.0[0] == 4 || self.action2.0[0] == 4) {
            return Err(BindingProblem::LayerFunctionWithMode);
        }
        if !press && (self.action.does_nothing() || second && self.action2.does_nothing()) {
            return Err(BindingProblem::MissingAction);
        }
        if !second && self.action2 != Action::NONE {
            return Err(BindingProblem::UnusedSecondAction(self.action2));
        }
        if count && !COUNT_RANGE.contains(&self.count) {
            return Err(BindingProblem::CountOutOfRange(self.count));
        }
        if self.time >= JITTER || time && !TIME_RANGE.contains(&self.time) {
            return Err(BindingProblem::TimeOutOfRange(self.time));
        }
        if self.jitter && !jitter {
            return Err(BindingProblem::JitterUnsupported);
        }
        Ok(())
    }

    /// What a key of `layer` does out of the box: Press, the factory action, no second action, count and time
    /// 10. Layers 0-4 share one layout; the Fn layer has its own.
    ///
    /// This is a table of key assignments only, for "restore this key" and "which key is this": not a profile.
    /// It has no actuation, travel, lighting, names or global settings, and nothing builds a
    /// [`Profile`](crate::Profile) from it, so a missing or broken profile is never replaced by factory data.
    ///
    /// The factory profile also stores a second action on A and D of layers 0 and 1 (D and A), while their mode
    /// is Press, which never uses it. The default here is [`Action::NONE`] for them as for every other key: it is
    /// what layers 2-4 hold and what the reference writes for a plain key (`gui.py:1019-1020`).
    ///
    /// # Errors
    /// If there is no such layer or key.
    pub fn factory(layer: usize, key: usize) -> Result<Self, ProfileError> {
        let table = if layer == FN_LAYER { &FN_ACTIONS } else { &BASE_ACTIONS };
        let [kind, code] =
            *table.get(key).filter(|_| layer < LAYERS).ok_or(ProfileError::NoSuchRecord { layer, key })?;
        Ok(Self {
            mode: KeyMode::Press,
            action: Action([kind, code, 0xff]),
            action2: Action::NONE,
            count: 10,
            time: 10,
            jitter: false,
        })
    }
}

/// Factory `[type][code]` of each key on layers 0-4 (the extra byte is 0xFF), one line per row of the board.
#[rustfmt::skip]
const BASE_ACTIONS: [[u8; 2]; NKEYS] = [
    [0, 0x29], [0, 0x3a], [0, 0x3b], [0, 0x3c], [0, 0x3d], [0, 0x3e], [0, 0x3f], [0, 0x40], [0, 0x41], [0, 0x42], [0, 0x43], [0, 0x44], [0, 0x45], [0, 0x46],
    [0, 0x35], [0, 0x1e], [0, 0x1f], [0, 0x20], [0, 0x21], [0, 0x22], [0, 0x23], [0, 0x24], [0, 0x25], [0, 0x26], [0, 0x27], [0, 0x2d], [0, 0x2e], [0, 0x2a], [0, 0x49], [0, 0x4b],
    [0, 0x2b], [0, 0x14], [0, 0x1a], [0, 0x08], [0, 0x15], [0, 0x17], [0, 0x1c], [0, 0x18], [0, 0x0c], [0, 0x12], [0, 0x13], [0, 0x2f], [0, 0x30], [0, 0x31], [0, 0x4c], [0, 0x4e],
    [0, 0x39], [0, 0x04], [0, 0x16], [0, 0x07], [0, 0x09], [0, 0x0a], [0, 0x0b], [0, 0x0d], [0, 0x0e], [0, 0x0f], [0, 0x33], [0, 0x34], [0, 0x28],
    [0, 0x81], [0, 0x1d], [0, 0x1b], [0, 0x06], [0, 0x19], [0, 0x05], [0, 0x11], [0, 0x10], [0, 0x36], [0, 0x37], [0, 0x38], [0, 0x85], [0, 0x52],
    [0, 0x80], [0, 0x83], [0, 0x82], [0, 0x2c], [0, 0x2c], [0, 0x2c], [0, 0x86], [4, 0x11], [0, 0x84], [0, 0x50], [0, 0x51], [0, 0x4f],
];

/// Factory `[type][code]` of each key on the Fn layer.
#[rustfmt::skip]
const FN_ACTIONS: [[u8; 2]; NKEYS] = [
    [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff],
    [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [3, 0x01], [3, 0x02], [3, 0x0c], [0, 0x4a], [7, 0x00],
    [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0x46], [0, 0x47], [0, 0x48], [0, 0xff], [3, 0x07], [3, 0x08], [3, 0x0b], [0, 0x4d], [7, 0x01],
    [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [3, 0x0e], [3, 0x0f], [0, 0xff],
    [0, 0x81], [4, 0x02], [4, 0x03], [4, 0x04], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0x85], [3, 0x0a],
    [0, 0x80], [4, 0x16], [0, 0x82], [0, 0xff], [0, 0xff], [0, 0xff], [0, 0x86], [4, 0xff], [0, 0x84], [3, 0x03], [3, 0x09], [3, 0x04],
];
