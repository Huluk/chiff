//! Pitches as keys: MIDI notes on the A4 = 440 Hz scale.

use core::array;
use std::sync::Arc;

use crate::math::note_of;

/// The pitch of A4 in Hz.
pub(crate) const A4_HZ: f64 = 440.0;

/// The MIDI note of A4.
pub(crate) const A4_KEY: u8 = 69;

/// A key: a MIDI note, 0 (C-1) to 127 (G9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Key(u8);

impl Key {
    /// The key's MIDI note number.
    pub(crate) const fn midi(self) -> u8 {
        self.0
    }

    /// The key's pitch in Hz with A4 at `a4` Hz.
    pub(crate) fn hz_at(self, a4: f64) -> f64 {
        a4 * 2f64.powf((f64::from(self.0) - f64::from(A4_KEY)) / 12.0)
    }

    /// The key's pitch in Hz at A4 = 440 Hz.
    pub(crate) fn hz(self) -> f64 {
        self.hz_at(A4_HZ)
    }
}

/// The keys by name, sharps as `Cs4`, octave −1 as `Cm1`.
macro_rules! keys {
    ($($first:literal: $($name:ident)+;)+) => {
        #[allow(non_upper_case_globals)]
        impl Key {
            $(keys!(@from $first; $($name)+);)+
        }
    };
    (@from $midi:expr; $name:ident $($rest:ident)*) => {
        pub(crate) const $name: Key = Key($midi);
        keys!(@from $midi + 1; $($rest)*);
    };
    (@from $midi:expr;) => {};
}

keys! {
    0: Cm1 Csm1 Dm1 Dsm1 Em1 Fm1 Fsm1 Gm1 Gsm1 Am1 Asm1 Bm1;
    12: C0 Cs0 D0 Ds0 E0 F0 Fs0 G0 Gs0 A0 As0 B0;
    24: C1 Cs1 D1 Ds1 E1 F1 Fs1 G1 Gs1 A1 As1 B1;
    36: C2 Cs2 D2 Ds2 E2 F2 Fs2 G2 Gs2 A2 As2 B2;
    48: C3 Cs3 D3 Ds3 E3 F3 Fs3 G3 Gs3 A3 As3 B3;
    60: C4 Cs4 D4 Ds4 E4 F4 Fs4 G4 Gs4 A4 As4 B4;
    72: C5 Cs5 D5 Ds5 E5 F5 Fs5 G5 Gs5 A5 As5 B5;
    84: C6 Cs6 D6 Ds6 E6 F6 Fs6 G6 Gs6 A6 As6 B6;
    96: C7 Cs7 D7 Ds7 E7 F7 Fs7 G7 Gs7 A7 As7 B7;
    108: C8 Cs8 D8 Ds8 E8 F8 Fs8 G8 Gs8 A8 As8 B8;
    120: C9 Cs9 D9 Ds9 E9 F9 Fs9 G9;
}

/// How far each key of an instrument is tuned from equal temperament at A4 =
/// 440 Hz, in thousandths of a cent; none for a key without a pitch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyTuning(Arc<[Option<i32>; 128]>);

impl KeyTuning {
    /// The tuning that gives each key its `hz`; none for equal temperament
    /// at A4 = 440 Hz.
    pub(crate) fn of(hz: impl Fn(u8) -> Option<f64>) -> Option<KeyTuning> {
        let off = |key: usize| {
            let semitones = note_of(hz(key as u8)?) - key as f64;
            Some((semitones * 100_000.0).round() as i32)
        };
        let keys = array::from_fn(off);
        (keys != [Some(0); 128]).then(|| KeyTuning(Arc::new(keys)))
    }

    /// Where `key`, at most 127, lies in equal temperament at A4 = 440 Hz,
    /// as a MIDI note, fractions included.
    pub(crate) fn place(&self, key: u8) -> Option<f64> {
        let off = self.0[usize::from(key)]?;
        Some(f64::from(key) + f64::from(off) / 100_000.0)
    }

    /// A hash of the tuning (FNV-1a), the same on every platform.
    pub(crate) fn mark(&self) -> u64 {
        let bytes = self
            .0
            .iter()
            .flat_map(|off| off.unwrap_or(i32::MIN).to_le_bytes());
        bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

/// The pitch in Hz of the MIDI `note`, fractions included, at A4 =
/// 440 Hz: the inverse of [`crate::math::note_of`].
pub(crate) fn hz_of(note: f64) -> f64 {
    A4_HZ * 2f64.powf((note - f64::from(A4_KEY)) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_every_midi_note() {
        assert_eq!(Key::Cm1.midi(), 0);
        assert_eq!(Key::C4.midi(), 60);
        assert_eq!(Key::A4.midi(), A4_KEY);
        assert_eq!(Key::As7.midi(), 106);
        assert_eq!(Key::G9.midi(), 127);
        assert_eq!((Key::A4.hz(), Key::A3.hz_at(442.0)), (440.0, 221.0));
        assert!((hz_of(note_of(261.63)) - 261.63).abs() < 1e-12);
    }

    #[test]
    fn tells_tunings_apart() {
        let at = |a4: f64| KeyTuning::of(|key| Some(Key(key).hz_at(a4)));
        assert_eq!(at(440.0), None);
        let (low, high) = (at(432.0).unwrap(), at(442.0).unwrap());
        assert!((low.place(60).unwrap() - 59.68233).abs() < 1e-9);
        assert_ne!(low.mark(), high.mark());
        let gap = KeyTuning::of(|key| (key != 60).then(|| Key(key).hz())).unwrap();
        assert_eq!((gap.place(60), gap.place(61)), (None, Some(61.0)));
    }
}
