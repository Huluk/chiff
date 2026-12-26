//! A piano's case, frame and soundboard struck by the hammer and the key: low
//! resonances that every key shares, swelling after the strike and ringing on
//! under the note. Fitted to three uprights; the grand's are the same,
//! ringing shorter.

use core::f64::consts::PI;

use crate::math::note_of;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::from_db;
use crate::synth::curve::{Curve, curve_at};
use crate::synth::let_go::Swing;

/// How a kind of piano's case is heard.
#[derive(Clone, Copy)]
pub(super) struct Case {
    /// How far its resonances together lie below the note where they are
    /// loudest, in dB.
    pub(super) levels: &'static Curve,
    /// How many times as long as the upright's they ring.
    pub(super) ring: f64,
}

/// A resonance of the case.
struct Resonance {
    hz: f64,
    db: f64,
    /// Seconds in which it falls by 1/e.
    ring: f64,
    /// How many half waves it bends in along the keyboard, the more the
    /// higher, and where they start, in half waves.
    bends: f64,
    turn: f64,
    phase: f64,
}

/// The case's resonances, drawn once and one and the same for all keys: one
/// in each 72nd of the octaves from 48 to 480 Hz, an octave 2 dB louder than
/// the one below, each up to 4 dB off that. Recorded, the sound below the
/// fundamental falls by 1/e in 0.16 s at first, in 0.3 s after half a second:
/// these fall in 0.08 to 0.28 s at 150 Hz, an octave higher in 2^-0.6 of it,
/// as recorded from 200 to 350 Hz.
const CASE: [Resonance; 72] = [
    of(48.83, -4.16, 0.3273, 1.235, 0.285, 1.120),
    of(50.94, -2.68, 0.4022, 1.554, 0.262, 5.979),
    of(51.33, -1.96, 0.2877, 1.712, 0.163, 3.833),
    of(54.36, -2.02, 0.1745, 1.710, 1.958, 5.750),
    of(55.26, -6.84, 0.1760, 1.310, 1.924, 4.939),
    of(57.16, -4.97, 0.4822, 1.573, 1.366, 4.169),
    of(58.59, -0.71, 0.1613, 2.001, 1.229, 6.018),
    of(60.26, -5.35, 0.2333, 2.141, 1.469, 3.349),
    of(62.00, -6.21, 0.1966, 1.439, 1.534, 2.822),
    of(64.49, -5.25, 0.3902, 2.227, 0.208, 0.739),
    of(67.56, -2.72, 0.1676, 1.741, 1.559, 3.814),
    of(69.89, 1.23, 0.2971, 2.330, 1.326, 1.476),
    of(72.52, -5.85, 0.2499, 1.932, 1.561, 1.861),
    of(73.83, -2.08, 0.1533, 1.812, 0.840, 5.956),
    of(75.17, -2.79, 0.1506, 1.971, 0.173, 3.238),
    of(79.52, -0.68, 0.2209, 1.977, 0.381, 3.229),
    of(80.38, -3.20, 0.3639, 1.838, 1.187, 0.963),
    of(84.45, -4.43, 0.3100, 2.501, 0.580, 2.829),
    of(86.14, -0.86, 0.1969, 2.612, 0.149, 1.367),
    of(88.83, -3.61, 0.1468, 2.275, 0.334, 4.480),
    of(93.01, -2.43, 0.2120, 2.585, 0.208, 4.188),
    of(94.54, -0.69, 0.1070, 2.877, 0.432, 1.179),
    of(99.75, -2.63, 0.2208, 2.306, 1.482, 6.056),
    of(103.31, -0.96, 0.1035, 2.425, 0.497, 0.543),
    of(103.90, 0.94, 0.3236, 2.047, 1.857, 4.385),
    of(108.60, 2.56, 0.1033, 2.879, 0.883, 1.178),
    of(113.18, 0.57, 0.1039, 2.831, 1.619, 4.203),
    of(117.47, -2.00, 0.0952, 2.294, 1.442, 2.689),
    of(119.49, 1.32, 0.1294, 2.505, 0.836, 2.409),
    of(123.64, -0.00, 0.1209, 2.256, 1.569, 5.749),
    of(126.65, -0.93, 0.1464, 3.234, 0.060, 4.153),
    of(132.96, 2.99, 0.2541, 2.559, 0.023, 1.935),
    of(134.02, -3.15, 0.1042, 3.174, 0.519, 5.919),
    of(141.19, 2.19, 0.1259, 2.927, 1.266, 3.486),
    of(142.58, 1.29, 0.1264, 2.697, 0.716, 2.440),
    of(150.55, -2.75, 0.1518, 3.107, 0.229, 4.289),
    of(155.26, 0.43, 0.1514, 3.518, 1.016, 0.308),
    of(157.48, 1.27, 0.1734, 2.764, 1.975, 1.217),
    of(162.21, 2.09, 0.0922, 3.271, 1.072, 0.769),
    of(169.74, -0.45, 0.0812, 3.027, 0.405, 5.117),
    of(175.27, 3.74, 0.2531, 3.338, 1.012, 2.295),
    of(183.41, -0.01, 0.1262, 3.546, 0.802, 1.818),
    of(187.70, 2.36, 0.0976, 2.924, 1.666, 4.998),
    of(196.03, 4.36, 0.0873, 3.766, 0.982, 5.957),
    of(199.65, 2.63, 0.2086, 2.863, 1.381, 6.224),
    of(205.06, 3.65, 0.2210, 3.424, 1.222, 0.706),
    of(212.40, 4.52, 0.1968, 3.601, 1.592, 3.015),
    of(220.38, 4.45, 0.2070, 3.517, 1.696, 2.137),
    of(225.64, 1.55, 0.1075, 3.722, 1.947, 4.454),
    of(234.32, -0.14, 0.0677, 3.975, 0.949, 0.732),
    of(243.99, 5.23, 0.1466, 3.619, 1.692, 3.144),
    of(245.81, -0.08, 0.1940, 3.383, 0.675, 0.555),
    of(259.12, 3.59, 0.1591, 3.457, 1.697, 6.159),
    of(268.59, 2.46, 0.1058, 3.671, 1.815, 4.372),
    of(270.62, 2.16, 0.1597, 3.692, 1.278, 5.671),
    of(283.90, -0.31, 0.1081, 3.350, 0.697, 3.196),
    of(296.02, 0.81, 0.1450, 3.396, 1.186, 3.773),
    of(302.11, -1.66, 0.0536, 4.008, 1.101, 6.221),
    of(311.87, 1.90, 0.0831, 4.350, 0.202, 4.346),
    of(322.71, 5.13, 0.1591, 4.106, 0.531, 3.029),
    of(336.03, -0.00, 0.0517, 4.136, 0.923, 4.497),
    of(344.20, 6.06, 0.0636, 4.148, 0.518, 0.998),
    of(355.61, 2.89, 0.0573, 4.308, 0.549, 4.637),
    of(360.62, 3.05, 0.1039, 3.801, 1.817, 3.122),
    of(376.79, 2.35, 0.1368, 4.527, 1.141, 2.190),
    of(395.73, 6.60, 0.1402, 4.128, 1.539, 0.869),
    of(404.84, 1.85, 0.1292, 4.576, 0.167, 5.905),
    of(411.93, 5.77, 0.0518, 4.795, 0.868, 2.536),
    of(424.24, 2.90, 0.0855, 4.226, 0.656, 0.181),
    of(443.91, 1.26, 0.0424, 4.197, 1.987, 3.630),
    of(458.76, 7.09, 0.0883, 4.016, 1.285, 2.194),
    of(472.64, 1.27, 0.1054, 4.356, 1.388, 4.527),
];

const fn of(hz: f64, db: f64, ring: f64, bends: f64, turn: f64, phase: f64) -> Resonance {
    Resonance {
        hz,
        db,
        ring,
        bends,
        turn,
        phase,
    }
}

/// How many periods it takes to swell, struck mezzo-forte, and by how many
/// octaves less per unit of emphasis: recorded, the sound from 50 to 100 Hz
/// is loudest after some 80 ms, that from 200 Hz up after 20.
const SWELLS: f64 = 2.0;
const SOONER: f64 = 0.6;

/// What the keys' own draws start from: of the seeds 1 to 24, the one nearest
/// to how revision 2 sounded whose notes all keep to `chiff-tune verify`.
const KEYS: i64 = 6;

/// How far one key moves a resonance more or less than its neighbours do, in
/// dB: recorded, the case's sound is alike from key to key, but not the same,
/// and 3 dB louder or softer.
const APART: f64 = 7.0;

/// How far another seed moves each resonance, in dB and radians: the same key
/// struck again gives nearly the same sound.
const MOVED: (f64, f64) = (1.0, 0.4);

impl Case {
    /// The resonances of the case struck by the key at `hz`, against a note
    /// whose first 0.3 s have a root mean square of 1.
    pub(super) fn struck(&self, hz: f64, emphasis: f64, seed: u64, rate: u32) -> Vec<Swing> {
        let mut stroke = Random::new(seed_for(seed_of(hz), seed as i64));
        let mut key = Random::new(seed_for(KEYS, seed_of(hz)));
        let louder = 5.0 * (2.0 * key.next_double() - 1.0);
        let place = (note_of(hz) - 21.0) / 87.0;
        let level = from_db(-curve_at(self.levels, hz)) * (2.0 / CASE.len() as f64).sqrt();
        let mut swings = Vec::new();
        for resonance in &CASE {
            let along = resonance.bends * place + resonance.turn;
            let shape = 0.5 + (PI * along).cos().abs();
            let mut moved = |most: f64| most * (2.0 * stroke.next_double() - 1.0);
            let db =
                resonance.db + louder + APART * (2.0 * key.next_double() - 1.0) + moved(MOVED.0);
            let size = level * from_db(db) * shape;
            let phase = resonance.phase + moved(MOVED.1);
            let swell = SWELLS / resonance.hz * 2f64.powf(-SOONER * emphasis);
            swings.push(Swing::new(
                size,
                phase,
                resonance.hz,
                1.0 / (self.ring * resonance.ring),
                rate,
            ));
            swings.push(Swing::new(-size, phase, resonance.hz, 1.0 / swell, rate));
        }
        swings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::rms_of;

    const RATE: u32 = 48_000;

    fn at(hz: f64, emphasis: f64, seed: u64) -> Vec<f64> {
        ringing(1.0, hz, emphasis, seed)
    }

    fn ringing(ring: f64, hz: f64, emphasis: f64, seed: u64) -> Vec<f64> {
        let mut sound = vec![0.0; 48_000];
        let levels = &[(60, 20.0)];
        let swings = Case { levels, ring }.struck(hz, emphasis, seed, RATE);
        Swing::add_all(&swings, &mut sound, usize::MAX, 1.0, 1e-6);
        sound
    }

    /// Its level in dB over `ms`.
    fn db(sound: &[f64], ms: core::ops::Range<usize>) -> f64 {
        let part = &sound[ms.start * 48..ms.end * 48];
        20.0 * rms_of(part, part.len()).ln() / core::f64::consts::LN_10
    }

    fn alike(a: &[f64], b: &[f64]) -> f64 {
        let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        product(a, b) / (product(a, a) * product(b, b)).sqrt()
    }

    #[test]
    fn it_swells_and_rings_on() {
        let sound = at(523.25, 0.0, 0);
        assert!(sound[0].abs() < 1e-9);
        let loudest = db(&sound, 15..50);
        assert!(db(&sound, 0..3) < loudest - 6.0);
        assert!((-40.0..-10.0).contains(&(db(&sound, 300..400) - loudest)));
    }

    #[test]
    fn it_rings_as_long_as_it_is_told() {
        let falls = |ring| {
            let sound = ringing(ring, 523.25, 0.0, 0);
            db(&sound, 15..50) - db(&sound, 200..300)
        };
        assert!(falls(0.5) > falls(1.0) + 6.0);
    }

    #[test]
    fn it_swells_sooner_the_harder_it_is_struck() {
        let start = |emphasis| db(&at(523.25, emphasis, 0), 0..8);
        assert!(start(-1.0) < start(0.0) && start(0.0) < start(1.0));
    }

    #[test]
    fn a_seed_changes_it_a_little() {
        let (one, other) = (at(523.25, 0.0, 1), at(523.25, 0.0, 2));
        assert_ne!(one, other);
        assert!(alike(&one, &other) > 0.9);
    }
}
