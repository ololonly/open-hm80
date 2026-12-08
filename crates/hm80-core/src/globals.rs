//! Typed edits of the global settings block (21 bytes, written with [`cmd::GLOBALS`](crate::cmd::GLOBALS)).
//!
//! Bytes as the reference uses them: [0] active layer, [2] lights on in bit 7 and auto-off minutes in bits 0-6,
//! [3] indicator light, [4..7] indicator hue, saturation and value, [7] Win-key lock, one bit per layer, [8] screen
//! page, [9..21] SOCD pairs. The keyboard changes [0] and [8] itself (Fn shortcuts), so the host edits the block it
//! last saw from the keyboard one setting at a time, never a whole block built elsewhere.

use crate::constants::{FN_LAYER, GLOBALS_SIZE, LAYERS, NKEYS};

/// Layers that have SOCD pairs: the block has room for pairs on the first three only.
pub const SOCD_LAYERS: usize = 3;
/// SOCD pairs per layer.
pub const SOCD_PAIRS: usize = 2;
/// Longest auto-off delay the reference offers, in minutes (0 = never).
pub const AUTO_OFF_MAX: u8 = 60;

const UNSET: u8 = 0xff;

/// Where pair `pair` of `layer` starts in the block: two key indices.
const fn socd_offset(layer: usize, pair: usize) -> usize {
    9 + layer * 4 + pair * 2
}

/// The SOCD pairs of every layer that has them: two key indices, or `None` where the slot is unset (`FF FF`).
#[must_use]
pub fn socd_pairs(globals: &[u8; GLOBALS_SIZE]) -> [[Option<[u8; 2]>; SOCD_PAIRS]; SOCD_LAYERS] {
    std::array::from_fn(|layer| {
        std::array::from_fn(|pair| {
            let o = socd_offset(layer, pair);
            (globals[o] != UNSET).then_some([globals[o], globals[o + 1]])
        })
    })
}

/// One setting of the global block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalEdit {
    /// Switch the keyboard to a layer among 0-4 (the Fn layer is only reached by holding Fn).
    ActiveLayer(usize),
    /// Turn all lights on or off.
    LightsOn(bool),
    /// Turn the lights off after this many idle minutes, 0 for never.
    AutoOff(u8),
    /// Turn the indicator light on or off.
    Indicator(bool),
    /// Lock or unlock the Win key on a layer.
    WinLock {
        /// The layer, 0-5.
        layer: usize,
        /// Whether the Win key does nothing there.
        locked: bool,
    },
    /// Set or clear an SOCD pair: while both keys are held, the last one pressed wins.
    SocdPair {
        /// The layer, below [`SOCD_LAYERS`].
        layer: usize,
        /// The pair slot, below [`SOCD_PAIRS`].
        pair: usize,
        /// Two distinct real keys, or `None` to clear the slot.
        keys: Option<[usize; 2]>,
    },
}

/// Why a global edit is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalsProblem {
    /// The layer is not one the setting has (the active layer is 0-4, SOCD pairs exist on 0-2).
    NoSuchLayer(usize),
    /// There is no such SOCD pair slot.
    NoSuchPair(usize),
    /// The auto-off delay is longer than [`AUTO_OFF_MAX`].
    AutoOffTooLong(u8),
    /// An SOCD key is not a real key.
    NoSuchKey(usize),
    /// Both SOCD keys are the same key.
    SameKey,
    /// The two keys have different switch travel on layer 0, which the reference refuses (reason unknown).
    TravelDiffers,
    /// A key is already in the layer's other pair.
    InOtherPair(usize),
}

impl GlobalEdit {
    /// Check the edit on its own: layer, pair and key indices, and ranges. [`crate::Profile::edit_globals`] adds the
    /// checks that need the profile.
    ///
    /// # Errors
    /// The first rule the edit breaks.
    pub fn check(self) -> Result<(), GlobalsProblem> {
        match self {
            Self::ActiveLayer(layer) if layer >= FN_LAYER => Err(GlobalsProblem::NoSuchLayer(layer)),
            Self::AutoOff(minutes) if minutes > AUTO_OFF_MAX => Err(GlobalsProblem::AutoOffTooLong(minutes)),
            Self::WinLock { layer, .. } if layer >= LAYERS => Err(GlobalsProblem::NoSuchLayer(layer)),
            Self::SocdPair { layer, .. } if layer >= SOCD_LAYERS => Err(GlobalsProblem::NoSuchLayer(layer)),
            Self::SocdPair { pair, .. } if pair >= SOCD_PAIRS => Err(GlobalsProblem::NoSuchPair(pair)),
            Self::SocdPair { keys: Some([a, b]), .. } => match [a, b].into_iter().find(|&k| k >= NKEYS) {
                Some(key) => Err(GlobalsProblem::NoSuchKey(key)),
                None if a == b => Err(GlobalsProblem::SameKey),
                None => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// Change only this setting's bits of `globals`. Call it only with an edit that passed [`GlobalEdit::check`].
    ///
    /// # Panics
    /// If the edit's indices are out of range (see [`GlobalEdit::check`]).
    #[allow(clippy::cast_possible_truncation)] // checked indices: layers < 6, keys < 84
    pub fn apply(self, globals: &mut [u8; GLOBALS_SIZE]) {
        let bit = |byte: &mut u8, mask: u8, on: bool| *byte = if on { *byte | mask } else { *byte & !mask };
        match self {
            Self::ActiveLayer(layer) => globals[0] = layer as u8,
            Self::LightsOn(on) => bit(&mut globals[2], 0x80, on),
            Self::AutoOff(minutes) => globals[2] = (globals[2] & 0x80) | (minutes & 0x7f),
            Self::Indicator(on) => globals[3] = u8::from(on),
            Self::WinLock { layer, locked } => bit(&mut globals[7], 1 << layer, locked),
            Self::SocdPair { layer, pair, keys } => {
                let o = socd_offset(layer, pair);
                let [a, b] = keys.map_or([UNSET; 2], |[a, b]| [a as u8, b as u8]);
                globals[o..o + 2].copy_from_slice(&[a, b]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACTORY: [u8; GLOBALS_SIZE] =
        [0, 0, 0x85, 1, 0, 0xff, 0xff, 0x20, 2, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];

    fn applied(edit: GlobalEdit) -> [u8; GLOBALS_SIZE] {
        edit.check().expect("valid");
        let mut g = FACTORY;
        edit.apply(&mut g);
        g
    }

    /// Bytes that differ from the factory block after `edit`, as `(index, value)`.
    fn changed(edit: GlobalEdit) -> Vec<(usize, u8)> {
        applied(edit).iter().zip(FACTORY).enumerate().filter(|(_, (a, b))| *a != b).map(|(i, (a, _))| (i, *a)).collect()
    }

    #[test]
    fn each_edit_changes_only_its_bits() {
        assert_eq!(changed(GlobalEdit::ActiveLayer(3)), [(0, 3)]);
        assert_eq!(changed(GlobalEdit::LightsOn(true)), [], "already on");
        assert_eq!(changed(GlobalEdit::LightsOn(false)), [(2, 0x05)]);
        assert_eq!(changed(GlobalEdit::AutoOff(60)), [(2, 0xbc)]);
        assert_eq!(changed(GlobalEdit::AutoOff(0)), [(2, 0x80)]);
        assert_eq!(changed(GlobalEdit::Indicator(false)), [(3, 0)]);
        assert_eq!(changed(GlobalEdit::WinLock { layer: 1, locked: true }), [(7, 0x22)]);
        assert_eq!(changed(GlobalEdit::WinLock { layer: 5, locked: false }), [(7, 0)]);
        assert_eq!(changed(GlobalEdit::SocdPair { layer: 1, pair: 1, keys: Some([47, 49]) }), [(15, 47), (16, 49)]);
    }

    #[test]
    fn socd_pairs_sit_at_9_plus_4_layer_plus_2_pair() {
        let mut g = FACTORY;
        for (layer, pair, keys) in [(0, 0, [1, 2]), (0, 1, [3, 4]), (1, 0, [5, 6]), (2, 1, [7, 8])] {
            GlobalEdit::SocdPair { layer, pair, keys: Some(keys) }.apply(&mut g);
        }
        assert_eq!(g[9..], [1, 2, 3, 4, 5, 6, 0xff, 0xff, 0xff, 0xff, 7, 8]);
        assert_eq!(g[..9], FACTORY[..9]);
        let pairs = socd_pairs(&g);
        assert_eq!(pairs, [[Some([1, 2]), Some([3, 4])], [Some([5, 6]), None], [None, Some([7, 8])]]);
        GlobalEdit::SocdPair { layer: 1, pair: 0, keys: None }.apply(&mut g);
        assert_eq!(g[13..15], [0xff, 0xff], "clearing writes FF FF");
        assert_eq!(socd_pairs(&FACTORY), [[None; SOCD_PAIRS]; SOCD_LAYERS]);
    }

    #[test]
    fn edits_out_of_range_are_refused() {
        use GlobalsProblem as P;
        let socd = |layer, pair, keys| GlobalEdit::SocdPair { layer, pair, keys };
        assert_eq!(GlobalEdit::ActiveLayer(FN_LAYER).check(), Err(P::NoSuchLayer(5)), "Fn is not a layer to switch to");
        assert_eq!(GlobalEdit::ActiveLayer(4).check(), Ok(()));
        assert_eq!(GlobalEdit::AutoOff(61).check(), Err(P::AutoOffTooLong(61)));
        assert_eq!(GlobalEdit::WinLock { layer: 6, locked: true }.check(), Err(P::NoSuchLayer(6)));
        assert_eq!(socd(3, 0, None).check(), Err(P::NoSuchLayer(3)));
        assert_eq!(socd(0, 2, None).check(), Err(P::NoSuchPair(2)));
        assert_eq!(socd(0, 0, Some([1, NKEYS])).check(), Err(P::NoSuchKey(NKEYS)));
        assert_eq!(socd(0, 0, Some([5, 5])).check(), Err(P::SameKey));
        assert_eq!(socd(2, 1, Some([0, NKEYS - 1])).check(), Ok(()));
    }
}
