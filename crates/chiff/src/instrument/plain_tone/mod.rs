//! The plain tone: Tontreffer's `Instrument.tone`, an `AdditiveSound` of
//! the plain harmonics with fades of 20 ms, at note loudness.

use crate::renderer::Scratch;
use crate::synth::loudness::with_note_loudness;
use crate::synth::tone_synth::synthesize_tone;
use crate::time::Micros;

/// Harmonics at amplitude 1/n, the plain tone.
pub(crate) const PLAIN_HARMONICS: [f64; 6] =
    [1.0, 1.0 / 2.0, 1.0 / 3.0, 1.0 / 4.0, 1.0 / 5.0, 1.0 / 6.0];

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
        hz,
        rate,
        length,
        &PLAIN_HARMONICS,
        Micros::from_millis(20),
        Micros::from_millis(20),
        0.8,
        &mut scratch.values,
        out,
    );
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

#[cfg(test)]
mod tests {
    use crate::fixtures::{BIT_EXACT, double, fields, int, sound_miss};
    use crate::{Instrument, Micros, Note, PlainTone, Renderer, Sound};

    const PLAIN_TONE: &str = include_str!("../../../fixtures/plain_tone.txt");

    /// Bit for bit against Tontreffer on the fixtures' platform (named in
    /// their header). Elsewhere each sample of the lines stored in full is
    /// within 2^-20 of Tontreffer's (−120 dBFS), and the hashed lines are
    /// skipped: they keep too few samples to check that promise.
    #[test]
    fn sounds_as_dart() {
        let mut checked = 0;
        let mut misses = Vec::new();
        for line in fields(PLAIN_TONE).filter(|line| BIT_EXACT || line[0] == "full") {
            let rate = int(line[1]) as u32;
            let hz = double(line[2]);
            let length = Micros(int(line[3]));
            let note = Note::new(Instrument::PlainTone(PlainTone::default()), hz, length);
            let got = Renderer::new(rate)
                .unwrap()
                .render(&Sound::Note(note))
                .unwrap()
                .samples;
            let case = format!("{rate} Hz rate, {hz} Hz, {} µs", length.0);
            let miss = sound_miss(&got, line[0], &line[4..]);
            if let Some(miss) = miss {
                misses.push(format!("{case}: {miss}"));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 105 } else { 27 });
    }
}
