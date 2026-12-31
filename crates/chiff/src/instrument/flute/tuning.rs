//! What the flute's recipe (`tuning/flute`) sees of its tables.

use super::{AIR, HIGH_PUFF, LinearCurve, PUFF, emphasis, kind};
use crate::instrument::FluteKind;
use crate::synth::emphasis::Change;

/// What an emphasis of 1 and of -1 add to the partials of `only` alone.
pub fn emphasis(only: FluteKind) -> (&'static Change, &'static Change) {
    let kind = kind(only);
    (kind.strong, kind.gentle)
}

/// How many times its own attack a high note's is at an emphasis of 1 and of
/// -1.
pub fn attack() -> (f64, f64) {
    (emphasis::ATTACK_STRONG, emphasis::ATTACK_GENTLE)
}

/// The breath from D6 up, chosen by ear: its high band's strength, the puff it
/// starts with in dB and the high band's share of that.
pub fn high_breath() -> [(&'static str, f64); 3] {
    let last = |curve: &LinearCurve| curve[curve.len() - 1].1;
    [
        ("air", last(AIR)),
        ("puff", last(PUFF)),
        ("high_puff", last(HIGH_PUFF)),
    ]
}
