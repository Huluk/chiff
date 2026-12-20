//! The metronome: Tontreffer's `metronomeTable`, a click of one damped
//! partial.

use crate::renderer::Scratch;
use crate::synth::hit::{self, HitNoise, HitPartial, HitTable};
use crate::time::Micros;

/// A click of one partial at 1.6 kHz, more than a fifth above the
/// highest fundamental sung (C6), decaying to 1/e every 4 ms, without
/// noise or room and without DC; its accent a major third higher (2 kHz)
/// and 3 dB louder.
const METRONOME: HitTable = HitTable {
    partials: &[HitPartial {
        hz: 1600.0,
        amplitude: 1.0,
        decay: Micros(4_000),
    }],
    noise: HitNoise {
        decay: Micros(1_000),
        low_hz: 0.0,
        high_hz: 0.0,
        amplitude: 0.0,
    },
    length: LENGTH,
    seed: 1,
    accent_db: 3.0,
    bright_db: 0.0,
    accent_ratio: 1.25,
    reflections: &[],
    without_dc: true,
};

/// How long a click of the metronome is.
pub(crate) const LENGTH: Micros = Micros(30_000);

/// Appends a click of the metronome to `out` at `rate`; returns how
/// many samples it appended.
pub(crate) fn render(
    accented: bool,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    hit::render(&METRONOME, accented, 0, rate, scratch, out)
}

#[cfg(test)]
mod tests {
    use crate::fixtures::{BIT_EXACT, fields, sound_miss};
    use crate::{Hit, Instrument, Metronome, Renderer, Sound, Strength};

    const FIXTURES: &str = include_str!("fixtures.txt");

    fn hit(strength: Strength, seed: u64) -> Sound {
        Sound::Hit(
            Hit::new(Instrument::Metronome(Metronome::default()))
                .strength(strength)
                .seed(seed),
        )
    }

    /// Bit for bit against Tontreffer on the fixtures' platform (named in
    /// their header); elsewhere the lines stored in full within 2^-20.
    #[test]
    fn sounds_as_dart() {
        let mut checked = 0;
        let mut misses = Vec::new();
        for line in fields(FIXTURES).filter(|line| BIT_EXACT || line[4] == "full") {
            let strength = match line[2] {
                "plain" => Strength::Plain,
                "accented" => Strength::Accented,
                other => panic!("unknown strength {other}"),
            };
            let mut renderer = Renderer::new(line[1].parse().unwrap()).unwrap();
            let got = renderer.render(&hit(strength, 0)).unwrap().samples;
            if let Some(miss) = sound_miss(&got, line[4], &line[5..]) {
                misses.push(format!("{}: {miss}", line[..4].join(" ")));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 14 } else { 10 });
    }

    #[test]
    fn ignores_the_seed() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for strength in [Strength::Plain, Strength::Accented] {
            let plain = renderer.render(&hit(strength, 0)).unwrap();
            assert_eq!(renderer.render(&hit(strength, u64::MAX)).unwrap(), plain);
        }
    }
}
