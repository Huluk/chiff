//! The upright's case, frame and soundboard struck by the hammer and the key:
//! low resonances that every key shares, swelling after the strike and ringing
//! on under the note.

use core::f64::consts::PI;

use crate::math::{self, note_of};
use crate::random::{Random, seed_for, seed_of};
use crate::signal::from_db;
use crate::synth::curve::{Curve, curve_at};
use crate::synth::let_go::Swing;

/// How many resonances, spread evenly over the octaves between these Hz.
const COUNT: u32 = 72;
const LOWEST: f64 = 48.0;
const HIGHEST: f64 = 480.0;

/// How much louder an octave is than the one below, and how far a resonance
/// lies off that either way, in dB.
const RISE: f64 = 2.0;
const UNEVEN: f64 = 4.0;

/// Seconds in which a resonance falls by 1/e, from the shortest to the
/// longest: recorded, the sound below the fundamental falls by 1/e in 0.16 s
/// at first, in 0.3 s after half a second. These hold at 150 Hz; an octave
/// higher they are shorter to this power of 2, as recorded from 200 to 350 Hz.
const RINGS: (f64, f64) = (0.08, 0.28);
const SHORTER: f64 = 0.6;

/// How many periods it takes to swell, struck mezzo-forte, and by how many
/// octaves less per unit of emphasis: recorded, the sound from 50 to 100 Hz
/// is loudest after some 80 ms, that from 200 Hz up after 20.
const SWELLS: f64 = 2.0;
const SOONER: f64 = 0.6;

/// How far one key moves a resonance more or less than its neighbours do, in
/// dB: recorded, the case's sound is alike from key to key, but not the same,
/// and 3 dB louder or softer.
const APART: f64 = 7.0;

/// How far another seed moves each resonance, in dB and radians: the same key
/// struck again gives nearly the same sound.
const MOVED: (f64, f64) = (1.0, 0.4);

/// The resonances of the case struck by the key at `hz`, against a note whose
/// first 0.3 s have a root mean square of 1, together `levels` dB below it
/// where they are loudest.
pub(super) fn struck(levels: &Curve, hz: f64, emphasis: f64, seed: u64, rate: u32) -> Vec<Swing> {
    // The case is one and the same for all keys.
    let mut case = Random::new(11);
    let mut stroke = Random::new(seed_for(seed_of(hz), seed as i64));
    let mut key = Random::new(seed_of(hz));
    let louder = 5.0 * (2.0 * key.next_double() - 1.0);
    let place = (note_of(hz) - 21.0) / 87.0;
    let level = from_db(-curve_at(levels, hz)) * math::sqrt(2.0 / f64::from(COUNT));
    let mut swings = Vec::new();
    for i in 0..COUNT {
        let mut any = || case.next_double();
        let at = (f64::from(i) + any()) / f64::from(COUNT);
        let mode = LOWEST * math::pow(HIGHEST / LOWEST, at);
        let uneven = UNEVEN * (2.0 * any() - 1.0);
        let octaves = math::ln(mode / 150.0) / core::f64::consts::LN_2;
        let ring =
            RINGS.0 * math::pow(RINGS.1 / RINGS.0, any()) * math::pow(2.0, -SHORTER * octaves);
        // Where along the keyboard it is moved, the more often the higher.
        let bends = 1.0 + 3.0 * at + any();
        let shape = 0.5 + math::cos(PI * (bends * place + 2.0 * any())).abs();
        let mut moved = |most: f64| most * (2.0 * stroke.next_double() - 1.0);
        let db = RISE * octaves
            + uneven
            + louder
            + APART * (2.0 * key.next_double() - 1.0)
            + moved(MOVED.0);
        let size = level * from_db(db) * shape;
        let phase = 2.0 * PI * any() + moved(MOVED.1);
        let swell = SWELLS / mode * math::pow(2.0, -SOONER * emphasis);
        swings.push(Swing::new(size, phase, mode, 1.0 / ring, rate));
        swings.push(Swing::new(-size, phase, mode, 1.0 / swell, rate));
    }
    swings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::rms_of;

    const RATE: u32 = 48_000;

    fn at(hz: f64, emphasis: f64, seed: u64) -> Vec<f64> {
        let mut sound = vec![0.0; 48_000];
        let swings = struck(&[(60, 20.0)], hz, emphasis, seed, RATE);
        Swing::add_all(&swings, &mut sound, usize::MAX, 1.0, 1e-6);
        sound
    }

    /// Its level in dB over `ms`.
    fn db(sound: &[f64], ms: core::ops::Range<usize>) -> f64 {
        let part = &sound[ms.start * 48..ms.end * 48];
        20.0 * math::ln(rms_of(part, part.len())) / core::f64::consts::LN_10
    }

    fn alike(a: &[f64], b: &[f64]) -> f64 {
        let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        product(a, b) / math::sqrt(product(a, a) * product(b, b))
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
