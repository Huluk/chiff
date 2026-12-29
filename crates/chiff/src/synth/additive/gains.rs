//! How the level of each partial moves: its wavering, its slow pulse and its
//! envelope.

use core::f64::consts::{LN_10, SQRT_2};

use super::{Envelopes, PULSE_HIGH, PULSE_LOW, band_noise, smooth_noise};
use crate::synth::rise;
use crate::time::{Micros, samples_for};

/// Natural log of 10 over 20: dB to a natural exponent.
pub(super) const LN10_PER_20: f64 = LN_10 / 20.0;

/// How the harmonics of a tone move slowly: harmonic n swells by
/// `db_per_cent[n - 1]` dB per cent of a vibrato's pitch and wanders at
/// random from 1.5 to 8 Hz by `wander[n - 1]` dB peak to peak, each on its
/// own course, those beyond a list as its last. Each keeps its mean power
/// while the note is held.
pub(crate) struct PartialPulsing {
    pub(crate) db_per_cent: Vec<f64>,
    pub(crate) wander: Vec<f64>,
}

/// Gains of one partial at `points` control points at `control_rate`, or
/// None if it keeps its level: wavering by up to ±`flutter` to a new value
/// about five times a second with randomness from `seed`, swinging by a
/// factor of e ^ (`tilt` × `sway`), times `pulse` and following
/// `envelope`, held at its last.
#[allow(clippy::too_many_arguments)]
pub(super) fn partial_gains(
    points: usize,
    control_rate: u32,
    flutter: f64,
    seed: i64,
    sway: Option<&[f64]>,
    tilt: f64,
    pulse: Option<&[f64]>,
    envelope: Option<&[f64]>,
) -> Option<Vec<f64>> {
    let swings = sway.filter(|_| tilt != 0.0);
    if flutter == 0.0 && swings.is_none() && pulse.is_none() && envelope.is_none() {
        return None;
    }
    let mut gains = vec![1.0; points];
    if flutter != 0.0 {
        let wavering = smooth_noise(points, control_rate, seed, 5.0);
        for (gain, &w) in gains.iter_mut().zip(&wavering) {
            *gain *= 1.0 + flutter * w;
        }
    }
    if let Some(sway) = swings {
        for (gain, &at) in gains.iter_mut().zip(sway) {
            *gain *= (tilt * at).exp();
        }
    }
    if let Some(pulse) = pulse {
        for (gain, &p) in gains.iter_mut().zip(pulse) {
            *gain *= p;
        }
    }
    if let Some(envelope) = envelope {
        for (j, gain) in gains.iter_mut().enumerate() {
            *gain *= envelope[j.min(envelope.len() - 1)];
        }
    }
    Some(gains)
}

/// The level of harmonic `index` + 1 as `pulsing` moves it, at `points`
/// control points at `control_rate`: its wander drawn from `seed`, as
/// loud over the first `measured` points as anywhere, at a mean power of
/// 1 over the points of `held`, swelling with `cents`, the vibrato's
/// offset at each point, if given.
#[allow(clippy::too_many_arguments)]
pub(super) fn pulsed_level(
    pulsing: &PartialPulsing,
    index: usize,
    cents: Option<&[f64]>,
    points: usize,
    measured: usize,
    control_rate: u32,
    held: (usize, usize),
    seed: i64,
) -> Vec<f64> {
    let at = |values: &[f64]| {
        if values.is_empty() {
            0.0
        } else {
            values[index.min(values.len() - 1)]
        }
    };
    let swell = at(&pulsing.db_per_cent);
    let spread = at(&pulsing.wander) / (2.0 * SQRT_2);
    let random = (spread != 0.0)
        .then(|| band_noise(points, control_rate, seed, PULSE_LOW, PULSE_HIGH, measured));
    let mut level: Vec<f64> = (0..points)
        .map(|j| {
            let db = swell * cents.map_or(0.0, |cents| cents[j])
                + spread * random.as_ref().map_or(0.0, |r| r[j]);
            (db * LN10_PER_20).exp()
        })
        .collect();
    of_unit_power(&mut level, held);
    level
}

/// How much the pulses of the partials of `amplitudes` move the power of
/// their sum at `points` control points.
pub(super) fn pulsed_power(
    amplitudes: &[f64],
    pulses: &[Option<Vec<f64>>],
    points: usize,
) -> Vec<f64> {
    let mut power = vec![0.0; points];
    let mut total = 0.0;
    for (&amplitude, pulse) in amplitudes.iter().zip(pulses) {
        let Some(pulse) = pulse else { continue };
        let weight = amplitude * amplitude;
        total += weight;
        for (p, &level) in power.iter_mut().zip(pulse) {
            *p += weight * level * level;
        }
    }
    for p in &mut power {
        *p = if total == 0.0 { 1.0 } else { *p / total };
    }
    power
}

/// The control points, `step` samples apart, of a tone `length` samples
/// long at `sample_rate` over which its slow movements keep their power:
/// from 0.5 s to 0.4 s before its end, or all of it where that leaves less
/// than 0.1 s.
pub(super) fn held_points(length: usize, sample_rate: u32, step: usize) -> (usize, usize) {
    let rate = f64::from(sample_rate);
    let from = (0.5 * rate).round() as i64;
    let to = length as i64 - (0.4 * rate).round() as i64;
    let (start, end) = if to - from < (0.1 * rate).round() as i64 {
        (0, length as i64)
    } else {
        (from, to)
    };
    let step = step as i64;
    (
        (start / step) as usize,
        (start / step + 1).max(end / step) as usize,
    )
}

/// `values` scaled to a mean square of 1 over the indices of `span`.
pub(super) fn of_unit_power(values: &mut [f64], (from, to): (usize, usize)) {
    let mut sum = 0.0;
    for &value in &values[from..to] {
        sum += value * value;
    }
    if sum == 0.0 {
        return;
    }
    let scale = 1.0 / (sum / (to - from) as f64).sqrt();
    for value in values {
        *value *= scale;
    }
}

/// `envelopes` with a gain each `step` samples, as interpolated between
/// theirs.
pub(super) fn restep(envelopes: &Envelopes, step: usize) -> Envelopes {
    let from = envelopes.step;
    let curve = |given: &Vec<f64>| {
        let count = if given.is_empty() {
            0
        } else {
            (given.len() - 1) * from / step + 1
        };
        (0..count)
            .map(|j| {
                let point = (j * step) as f64 / from as f64;
                let before = point.floor() as usize;
                let after = (before + 1).min(given.len() - 1);
                given[before] + (given[after] - given[before]) * (point - before as f64)
            })
            .collect()
    };
    Envelopes {
        step,
        gains: envelopes.gains.iter().map(curve).collect(),
    }
}

/// Steps of the curves of [`bloom_envelopes`].
const BLOOM_STEP: Micros = Micros(5000);

/// Volume curves of the `harmonics` partials of a note at `frequency`
/// that set in after `bloom`, in seconds, of the partial's Hz and the
/// note's: each partial rises as a raised cosine from its delay over as
/// long again, held at full level after.
pub(crate) fn bloom_envelopes(
    bloom: impl Fn(f64, f64) -> f64,
    frequency: f64,
    harmonics: usize,
    sample_rate: u32,
) -> Envelopes {
    let step = samples_for(BLOOM_STEP, sample_rate) as usize;
    let seconds = step as f64 / f64::from(sample_rate);
    let gains = (1..=harmonics)
        .map(|n| {
            let delay = bloom(n as f64 * frequency, frequency);
            if delay <= 0.0 {
                return vec![1.0];
            }
            let mut curve = Vec::new();
            let mut j = 0;
            while j as f64 * seconds <= 2.0 * delay + seconds {
                curve.push(bloom_gain(delay, j as f64 * seconds));
                j += 1;
            }
            curve
        })
        .collect();
    Envelopes { step, gains }
}

/// The gain, `seconds` into a note, of a partial that sets in after `delay`
/// seconds.
pub(crate) fn bloom_gain(delay: f64, seconds: f64) -> f64 {
    if delay <= 0.0 {
        return 1.0;
    }
    rise(((seconds - delay) / delay).clamp(0.0, 1.0))
}

/// Weight of a partial at `hz` in a bloom whose middle partials, from
/// `low` to `high` Hz, come latest: falling as a raised cosine over
/// `below` octaves under them and `above` octaves over them.
pub(crate) fn bloom_band(hz: f64, low: f64, high: f64, below: f64, above: f64) -> f64 {
    let octaves = |from: f64, to: f64| (to / from).ln() / core::f64::consts::LN_2;
    if hz < low {
        return rise((1.0 - octaves(hz, low) / below).clamp(0.0, 1.0));
    }
    if hz > high {
        return rise((1.0 - octaves(high, hz) / above).clamp(0.0, 1.0));
    }
    1.0
}
