//! The plain tone: Tontreffer's `Instrument.tone`, an `AdditiveSound` of
//! the plain harmonics with fades of 20 ms, at note loudness.

use crate::renderer::Scratch;
use crate::synth::additive::{Tone, synthesize_tone};
use crate::synth::attack_point;
use crate::synth::loudness::LEVEL_REFERENCE;
use crate::time::Micros;

/// Harmonics at amplitude 1/n, the plain tone.
pub(crate) const PLAIN_HARMONICS: [f64; 6] =
    [1.0, 1.0 / 2.0, 1.0 / 3.0, 1.0 / 4.0, 1.0 / 5.0, 1.0 / 6.0];

/// How long the plain tone fades out.
pub(crate) const RELEASE: Micros = Micros(20_000);

/// How long it fades in.
const ATTACK: Micros = Micros(20_000);

/// When a plain tone is heard to start.
pub(crate) fn attack_point() -> Micros {
    attack_point::of_rise(ATTACK)
}

/// The lowest pitch the plain tone cannot render at `rate`: half of it.
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    f64::from(rate) / 2.0
}

/// Appends the plain tone at `hz`, `length` long, to `out` at `rate`;
/// returns how many samples it appended.
pub(crate) fn render(
    hz: f64,
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_tone(
        &Tone {
            attack: ATTACK,
            release: RELEASE,
            reference: Some(LEVEL_REFERENCE),
            at_note_loudness: true,
            ..Tone::new(hz, rate, length, &PLAIN_HARMONICS)
        },
        &mut scratch.values,
        out,
    );
    out.len() - start
}
