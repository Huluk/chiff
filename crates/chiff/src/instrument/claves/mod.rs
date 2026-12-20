//! The claves: Tontreffer's `clavesTable`, a hit of damped partials,
//! stick noise and early reflections.

use crate::renderer::Scratch;
use crate::synth::hit::{self, HitNoise, HitPartial, HitReflection, HitTable};
use crate::time::Micros;

/// One pair of hardwood sticks, fitted to the first 50 ms of VCSL's
/// Claves1_Hit_v2_rr1_Mid.wav (CC0): five partials, the strongest at
/// 1996 Hz in a cluster with two weaker ones that beat with it, two above
/// 4.5 kHz decaying fast; the stick noise's band and decay from its first
/// 3 ms. Its level against the partials, the accent and the reflections
/// by ear. 250 ms long, as the hit reaches −60 dB at about 230 ms.
const CLAVES: HitTable = HitTable {
    partials: &[
        HitPartial {
            hz: 1996.0,
            amplitude: 1.0,
            decay: Micros(24_000),
        },
        HitPartial {
            hz: 1847.0,
            amplitude: 0.452,
            decay: Micros(41_000),
        },
        HitPartial {
            hz: 2041.0,
            amplitude: 0.359,
            decay: Micros(23_000),
        },
        HitPartial {
            hz: 4656.0,
            amplitude: 0.589,
            decay: Micros(4_800),
        },
        HitPartial {
            hz: 4535.0,
            amplitude: 0.339,
            decay: Micros(14_000),
        },
    ],
    noise: HitNoise {
        decay: Micros(3_000),
        low_hz: 2500.0,
        high_hz: 7000.0,
        amplitude: 0.316,
    },
    length: LENGTH,
    seed: 1,
    accent_db: 5.0,
    bright_db: 3.0,
    accent_ratio: 1.0,
    reflections: &[
        HitReflection {
            delay: Micros(7_000),
            level_db: -16.0,
            low_pass_hz: 5000.0,
        },
        HitReflection {
            delay: Micros(13_000),
            level_db: -19.0,
            low_pass_hz: 4000.0,
        },
        HitReflection {
            delay: Micros(23_000),
            level_db: -22.0,
            low_pass_hz: 3500.0,
        },
    ],
    without_dc: false,
};

/// How long a hit of the claves is.
pub(crate) const LENGTH: Micros = Micros(250_000);

/// Appends a hit of the claves to `out` at `rate`; returns how many
/// samples it appended.
pub(crate) fn render(
    accented: bool,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    hit::render(&CLAVES, accented, seed, rate, scratch, out)
}

#[cfg(test)]
mod tests {
    use crate::fixtures::{BIT_EXACT, fields, sound_miss};
    use crate::{Claves, Hit, Instrument, Renderer, Sound, Strength};

    const FIXTURES: &str = include_str!("fixtures.txt");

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
            let hit = Hit::new(Instrument::Claves(Claves::default()))
                .strength(strength)
                .seed(line[3].parse().unwrap());
            let mut renderer = Renderer::new(line[1].parse().unwrap()).unwrap();
            let got = renderer.render(&Sound::Hit(hit)).unwrap().samples;
            if let Some(miss) = sound_miss(&got, line[4], &line[5..]) {
                misses.push(format!("{}: {miss}", line[..4].join(" ")));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 22 } else { 2 });
    }
}
