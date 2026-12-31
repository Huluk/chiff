//! The flute's melodies: Tontreffer's `SequenceRequest` of the flute
//! (`tone/request.dart`) with its `fluteArticulation`
//! (`instrument/articulation.dart`), played as [`crate::synth::run`]
//! has it.

use crate::pitch::Key;
use crate::synth::run::Articulation;
use crate::time::Micros;

/// How a flautist parts and joins the notes of a run. A tongued note
/// following another closely speaks in 0.3 or 0.45 of the flute's own
/// attack, as the tongued notes of the URMP pieces (CC0) and the AMT
/// flute set (CC BY 4.0) rise 0.33 as fast below 250 ms and 0.45 from
/// 500 ms; any other in 0.3, 0.55 or the whole of it. A tongued note's
/// start goes on as the note of the flute's own attack from 500 ms, past
/// that attack (380 ms at most) and the burst of its breath (over by
/// 490 ms), over 50 ms. A note shorter than 120 ms is slurred, by a
/// crossfade fitted to the AMT set's legato pairs below C5, C5–B5 and
/// from C6.
pub(crate) const ARTICULATION: &Articulation = &Articulation {
    tongued_shares: &[0.3, 0.45],
    phrase_shares: &[0.3, 0.55, 1.0],
    tongued_start: Micros(500_000),
    tongued_crossfade: Micros(50_000),
    slur_limit: Micros(120_000),
    slur_crossfades: &[
        (Key::Cm1, Micros(70_000), Micros(100_000), Micros(70_000)),
        (Key::C5, Micros(80_000), Micros(100_000), Micros(70_000)),
        (Key::C6, Micros(110_000), Micros(120_000), Micros(60_000)),
    ],
};
