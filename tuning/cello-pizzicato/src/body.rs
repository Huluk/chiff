//! What sounds of a pluck but its string: the cello's body, tapped as the string lets
//! go, a few resonances at the same Hz whatever the note.

use chiff_tune::least_squares::solve;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::{db, median};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use tune_harp::partials::{Swing, onset};

/// How long after the onset the body is listened to, in s, and up to what Hz.
const LASTS: f64 = 0.25;
const HIGHEST: f64 = 650.0;

/// Every how many samples of the recordings' 44.1 kHz one is kept, once what lies
/// above [`HIGHEST`] is taken off.
const KEPT: usize = 16;
const REACH: isize = 200;

/// The least and the most a resonance may ring: its quality.
const QUALITY: (f64, f64) = (8.0, 40.0);

/// How far a resonance may move from where the fit starts, as a share.
const MOVES: f64 = 0.06;

/// A partial this near a resonance, as a share of its Hz, hides it.
const HIDES: f64 = 0.12;

/// What a recorded pluck has beside its string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rest {
    /// The Hz of the string.
    pub hz: f64,
    /// The sound less the string's swings from the onset on, below [`HIGHEST`], against
    /// how strong the string is, see [`strength`].
    pub sound: Vec<f32>,
    /// Samples of it per s.
    pub rate: f64,
}

/// How strong a string of `swings` is 60 ms after its onset, as chiff takes it.
pub fn strength(swings: &[Swing]) -> f64 {
    let powers = swings
        .iter()
        .map(|s| (s.size * (-s.loss * 0.06).exp()).powi(2));
    powers.sum::<f64>().sqrt()
}

/// What `audio` has beside the string at `hz` of `swings`.
pub fn rest(audio: &Audio, hz: f64, swings: &[Swing]) -> Rest {
    let rate = f64::from(audio.rate);
    let start = onset(&audio.samples, rate);
    let count = ((LASTS * rate) as usize).min(audio.samples.len() - start);
    let mut left = audio.samples[start..start + count].to_vec();
    for s in swings {
        for (i, v) in left.iter_mut().enumerate() {
            let t = i as f64 / rate;
            *v -= s.size * (-s.loss * t).exp() * (TAU * (s.ratio * hz * t + s.phase)).cos();
        }
    }
    let strong = strength(swings);
    // A low-pass, a windowed sinc; silence before the onset.
    let weight = |i: isize| {
        let t = i as f64 / rate;
        let sinc = if i == 0 {
            2.0 * HIGHEST
        } else {
            (TAU * HIGHEST * t).sin() / (PI * t)
        };
        let window = 0.5 + 0.5 * (PI * i as f64 / REACH as f64).cos();
        sinc / rate * window
    };
    let weights: Vec<f64> = (-REACH..=REACH).map(weight).collect();
    let at = |i: usize| {
        let of = weights
            .iter()
            .zip(-REACH..)
            .filter_map(|(w, k)| Some(w * left.get(usize::try_from(i as isize + k).ok()?)?));
        (of.sum::<f64>() / strong) as f32
    };
    Rest {
        hz,
        sound: (0..count).step_by(KEPT).map(at).collect(),
        rate: rate / KEPT as f64,
    }
}

/// A resonance as the plucks tap it, as chiff's `Tap`: Hz, loss per s, level in dB and
/// phase in turns.
pub type Tap = (f64, f64, f64, f64);

/// The taps of each of `rests` on resonances of `poles`, Hz and quality: the cosine's
/// and the sine's size of each, and what share of all of it they explain.
fn tapped(rests: &[&Rest], poles: &[(f64, f64)]) -> (Vec<Vec<f64>>, f64) {
    let (mut all, mut explained) = (0.0, 0.0);
    let Some(first) = rests.first() else {
        return (Vec::new(), 0.0);
    };
    let count = (LASTS * first.rate) as usize;
    let mut ways: Vec<Vec<f64>> = Vec::new();
    for &(hz, quality) in poles {
        for quarter in [0.0, 0.25] {
            let at = |i: usize| {
                let t = i as f64 / first.rate;
                (-PI * hz / quality * t).exp() * (TAU * (hz * t + quarter)).cos()
            };
            ways.push((0..count).map(at).collect());
        }
    }
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let products: Vec<Vec<f64>> = ways
        .iter()
        .map(|a| ways.iter().map(|b| dot(a, b)).collect())
        .collect();
    let of = |rest: &&Rest| {
        let sound: Vec<f64> = rest.sound.iter().map(|&v| f64::from(v)).collect();
        let along: Vec<f64> = ways.iter().map(|way| dot(way, &sound)).collect();
        let sizes = solve(products.clone(), along.clone()).unwrap_or(vec![0.0; ways.len()]);
        // Each pluck counts alike.
        all += 1.0;
        explained += dot(&sizes, &along) / dot(&sound, &sound).max(1e-30);
        sizes
    };
    let sizes = rests.iter().map(of).collect();
    (sizes, explained / all)
}

/// The body fitted to `rests`: resonances near each of `from` Hz, and what share of
/// the rests they explain.
pub fn fit(rests: &[&Rest], from: &[f64]) -> (Vec<Tap>, f64) {
    let mut poles: Vec<(f64, f64)> = from.iter().map(|&hz| (hz, 15.0)).collect();
    let share = |poles: &[(f64, f64)]| tapped(rests, poles).1;
    let mut best = share(&poles);
    let (mut wide, mut longer) = (0.03, 1.5);
    for _ in 0..5 {
        for i in 0..poles.len() {
            let (hz, quality) = poles[i];
            let tries = [
                (hz * (1.0 - wide), quality),
                (hz * (1.0 + wide), quality),
                (hz, quality / longer),
                (hz, quality * longer),
            ];
            for (hz, quality) in tries {
                let mut other = poles.clone();
                let most = (from[i] * (1.0 - MOVES), from[i] * (1.0 + MOVES));
                other[i] = (
                    hz.clamp(most.0, most.1),
                    quality.clamp(QUALITY.0, QUALITY.1),
                );
                let found = share(&other);
                if found > best {
                    (best, poles) = (found, other);
                }
            }
        }
        wide /= 1.8;
        longer = 1.0 + (longer - 1.0) / 1.5;
    }
    let (sizes, _) = tapped(rests, &poles);
    let tap = |(i, &(hz, quality)): (usize, &(f64, f64))| {
        let heard = heard(rests, &sizes, hz, i);
        let levels: Vec<f64> = heard.iter().map(|(a, b)| db(a * a + b * b)).collect();
        let size = |&(a, b): &(f64, f64)| (a * a + b * b).sqrt();
        let along: f64 = heard.iter().map(|of| of.0 / size(of)).sum();
        let across: f64 = heard.iter().map(|of| of.1 / size(of)).sum();
        // The ways are cos(x) and cos(x + 1/4): a cos(x) + b cos(x + 1/4) has the
        // phase of a + ib.
        let phase = (across.atan2(along) / TAU).rem_euclid(1.0);
        (
            hz,
            PI * hz / quality,
            median(&levels).unwrap_or(-60.0),
            phase,
        )
    };
    (poles.iter().enumerate().map(tap).collect(), best)
}

/// The sizes of resonance `i` at `hz` in those of `rests` whose partials do not hide it.
fn heard(rests: &[&Rest], sizes: &[Vec<f64>], hz: f64, i: usize) -> Vec<(f64, f64)> {
    let clear = |own: f64| ((hz / own).round().max(1.0) * own / hz - 1.0).abs() > HIDES;
    rests
        .iter()
        .zip(sizes)
        .filter(|(rest, _)| clear(rest.hz))
        .map(|(_, sizes)| (sizes[2 * i], sizes[2 * i + 1]))
        .collect()
}

/// The median level in dB at which `rests` tap each of `taps`.
pub fn levels(rests: &[&Rest], taps: &[Tap]) -> Vec<f64> {
    let poles: Vec<(f64, f64)> = taps.iter().map(|t| (t.0, PI * t.0 / t.1)).collect();
    let (sizes, _) = tapped(rests, &poles);
    let level = |(i, tap): (usize, &Tap)| {
        let heard = heard(rests, &sizes, tap.0, i);
        median(
            &heard
                .iter()
                .map(|(a, b)| db(a * a + b * b))
                .collect::<Vec<_>>(),
        )
    };
    taps.iter().enumerate().filter_map(level).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string with a body under it: the body's resonances are found again.
    #[test]
    fn finds_the_body_under_a_string() {
        let rate = 44_100;
        let pluck = |hz: f64| {
            let string = Swing {
                partial: 1,
                ratio: 1.0,
                loss: 3.0,
                size: 0.1,
                phase: 0.0,
            };
            let strong = strength(&[string]);
            let sound = |i: usize| {
                let t = i as f64 / f64::from(rate);
                let body = |hz: f64, loss: f64, db: f64, phase: f64| {
                    strong
                        * 10f64.powf(db / 20.0)
                        * (-loss * t).exp()
                        * (TAU * (hz * t + phase)).cos()
                };
                0.1 * (-3.0 * t).exp() * (TAU * hz * t).cos()
                    + body(100.0, 20.0, -10.0, 0.0)
                    + body(200.0, 40.0, -4.0, 0.3)
            };
            let mut samples = vec![0.0; 2000];
            samples.extend((0..20_000).map(sound));
            // The swings of a recorded string are counted from the onset heard.
            let heard = onset(&samples, f64::from(rate)) as f64 - 2000.0;
            let phase = hz * heard / f64::from(rate);
            rest(&Audio { samples, rate }, hz, &[Swing { phase, ..string }])
        };
        let rests = [330.0, 440.0, 510.0].map(pluck);
        let rests: Vec<&Rest> = rests.iter().collect();
        let (taps, share) = fit(&rests, &[97.0, 205.0]);
        assert!(share > 0.8, "{share}");
        for (tap, (hz, db)) in taps.iter().zip([(100.0, -10.0), (200.0, -4.0)]) {
            assert!((tap.0 / hz - 1.0).abs() < 0.02, "{tap:?}");
            assert!((tap.2 - db).abs() < 2.5, "{tap:?}");
        }
    }
}
