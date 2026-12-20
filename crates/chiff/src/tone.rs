//! The plain tone: Tontreffer's `Instrument.tone`, an `AdditiveSound` of
//! the plain harmonics with fades of 20 ms, at note loudness.

use crate::renderer::Scratch;
use crate::synth::loudness::with_note_loudness;
use crate::synth::tone_synth::{PLAIN_HARMONICS, synthesize_tone};
use crate::time::Micros;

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
    use crate::fixtures::{BIT_EXACT, double, fields, int, libm_matches};
    use crate::{Instrument, Micros, Note, Renderer, Sound, Tone};

    const TONE: &str = include_str!("../fixtures/tone.txt");

    /// FNV-1a 64 of the samples' bits, little-endian, as the fixture
    /// script hashes them.
    fn fnv(samples: &[f32]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }

    fn sample(field: &str) -> f32 {
        f32::from_bits(
            u32::from_str_radix(field, 16).unwrap_or_else(|_| panic!("not hex: {field}")),
        )
    }

    /// The first sample of `got` from `from` that differs from `want`.
    fn first_miss(got: &[f32], from: usize, want: &[&str]) -> Option<String> {
        want.iter().enumerate().find_map(|(k, w)| {
            let g = got[from + k];
            let w = sample(w);
            (!libm_matches(f64::from(g), f64::from(w)))
                .then(|| format!("sample {}: {g} against {w}", from + k))
        })
    }

    /// Bit for bit against Tontreffer on the fixtures' platform (named in
    /// their header). Elsewhere each sample of the lines stored in full is
    /// within 2^-20 of Tontreffer's, relative, and the hashed lines are
    /// skipped: they keep too few samples to check that promise.
    #[test]
    fn sounds_as_dart() {
        let mut checked = 0;
        let mut misses = Vec::new();
        for line in fields(TONE).filter(|line| BIT_EXACT || line[0] == "full") {
            let rate = int(line[1]) as u32;
            let hz = double(line[2]);
            let length = Micros(int(line[3]));
            let note = Note::new(Instrument::Tone(Tone::default()), hz, length);
            let got = Renderer::new(rate)
                .unwrap()
                .render(&Sound::Note(note))
                .unwrap()
                .samples;
            let case = format!("{rate} Hz rate, {hz} Hz, {} µs", length.0);
            let miss = match line[0] {
                "full" if got.len() != line.len() - 4 => {
                    Some(format!("{} samples, not {}", got.len(), line.len() - 4))
                }
                "full" => first_miss(&got, 0, &line[4..]),
                "hashed" => {
                    let count = int(line[4]) as usize;
                    let (head, rest) = line[6..].split_at(16);
                    let (middle, last) = rest[1..].split_at(16);
                    if got.len() != count {
                        Some(format!("{} samples, not {count}", got.len()))
                    } else {
                        first_miss(&got, 0, head)
                            .or_else(|| first_miss(&got, int(rest[0]) as usize, middle))
                            .or_else(|| first_miss(&got, count - 16, last))
                            .or_else(|| {
                                (format!("{:016x}", fnv(&got)) != line[5])
                                    .then(|| "hash differs".to_string())
                            })
                    }
                }
                other => panic!("unknown line {other}"),
            };
            if let Some(miss) = miss {
                misses.push(format!("{case}: {miss}"));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 105 } else { 27 });
    }

    /// As Tontreffer: a pitch so low that the peak gain overflows gives
    /// NaN and infinite samples.
    #[test]
    fn overflows_as_dart_below_any_pitch() {
        let note = Note::new(Instrument::Tone(Tone::default()), 1e-307, Micros(100));
        let got = Renderer::new(44_100)
            .unwrap()
            .render(&Sound::Note(note))
            .unwrap()
            .samples;
        if BIT_EXACT {
            let bits: Vec<u32> = got.iter().map(|s| s.to_bits()).collect();
            assert_eq!(bits, [0x7fc0_0000, 0x7f80_0000, 0x7f80_0000, 0x7fc0_0000]);
        } else {
            assert_eq!(got.len(), 4);
            assert!(got[0].is_nan() && got[3].is_nan());
            assert_eq!(got[1..3], [f32::INFINITY; 2]);
        }
    }
}
