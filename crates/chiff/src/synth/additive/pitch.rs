//! The pitch of an additive tone: its steps and approach, vibrato,
//! drift and jitter.

use super::{LN2_PER_CENT, Tone, smooth_noise};
use crate::math;
use crate::random::seed_for;
use crate::synth::glide::{PitchStep, frequencies_at};
use crate::synth::rise;
use crate::time::{Micros, samples_for};

/// The pitch of `tone` over `length` samples at `sample_rate`, as
/// shifts of its frequency by that fraction per sample: through its steps,
/// swinging by its vibrato's cents at `sway`, drifting slowly by up to
/// its drift and jittering once per period by up to its jitter, times
/// `jitter_scale` at each sample if given, the jitter starting its puff
/// times stronger again, fading with a time constant of 30 ms; with its
/// approach, starting off the note. The drift is centred on a single note
/// over its first 0.8 s, where its pitch is judged, or on the steady part
/// of each step. The frequencies of `tone` and its steps are above 0 Hz.
pub(super) fn pitch_curve(
    tone: &Tone<'_>,
    length: usize,
    sample_rate: u32,
    sway: Option<&[f64]>,
    jitter_scale: Option<&[f64]>,
) -> Vec<f64> {
    let rate = f64::from(sample_rate);
    let frequency = tone.frequency;
    let vibrato_cents = tone.vibrato.as_ref().map_or(0.0, |vibrato| vibrato.cents);
    let (drift_cents, jitter_cents) = (tone.drift_cents, tone.jitter_cents);
    let drift = (drift_cents != 0.0).then(|| {
        let mut drift = smooth_noise(length, sample_rate, seed_for(-1, tone.seed), 2.5);
        centre_drift(&mut drift, sample_rate, tone.steps, tone.drift_settles);
        drift
    });
    let jitter = (jitter_cents != 0.0)
        .then(|| smooth_noise(length, sample_rate, seed_for(-2, tone.seed), frequency));
    let notes = frequencies_at(frequency, tone.steps, length, sample_rate);
    let fading = (-1.0 / (0.03 * rate)).exp();
    let mut puff = tone.jitter_puff;
    let gliding = tone
        .approach
        .map_or(0, |approach| samples_for(approach.glide, sample_rate));
    let at = |values: Option<&[f64]>, i: usize, otherwise: f64| values.map_or(otherwise, |v| v[i]);
    (0..length)
        .map(|i| {
            let shake = jitter_cents * at(jitter_scale, i, 1.0) * at(jitter.as_deref(), i, 0.0);
            let mut cents = vibrato_cents * at(sway, i, 0.0)
                + drift_cents * at(drift.as_deref(), i, 0.0)
                + shake;
            if puff != 0.0 {
                cents += puff * shake;
                puff *= fading;
            }
            if let Some(approach) = tone.approach
                && (i as i64) < gliding
            {
                cents += approach.cents * (1.0 - rise(i as f64 / gliding as f64));
            }
            notes[i] / frequency * exp_near_0(cents * LN2_PER_CENT) - 1.0
        })
        .collect()
}

/// e to the `x`, to within 1e-15: by its series where `x` is small, as it is
/// within a semitone.
fn exp_near_0(x: f64) -> f64 {
    if x.abs() > 0.06 {
        return x.exp();
    }
    const INVERSE: [f64; 10] = {
        let mut inverse = [0.0; 10];
        let mut k = 1;
        while k < 10 {
            inverse[k] = 1.0 / k as f64;
            k += 1;
        }
        inverse
    };
    let mut sum = 1.0;
    for k in (1..10).rev() {
        sum = 1.0 + x * sum * INVERSE[k];
    }
    sum
}

/// `drift` less its mean over a single note's first 0.8 s, or over the
/// steady part of each of `steps`, moving from one mean to the next
/// along a raised cosine over each glide. A single note's that `settles`
/// gives its mean back over the next 0.8 s, so that a long note is not
/// held off its pitch by how it began.
fn centre_drift(drift: &mut [f64], sample_rate: u32, steps: &[PitchStep], settles: bool) {
    let length = drift.len();
    let mean_in = |drift: &[f64], from: usize, to: usize| {
        if to <= from {
            return 0.0;
        }
        let sum = drift[from..to].iter().fold(0.0, |sum, &value| sum + value);
        sum / (to - from) as f64
    };
    if steps.is_empty() {
        let judged = (0.8 * f64::from(sample_rate)).round() as usize;
        let mean = mean_in(drift, 0, length.min(judged));
        for (i, value) in drift.iter_mut().enumerate() {
            let left = if settles && i > judged {
                1.0 - rise(math::min(i as f64 / judged as f64 - 1.0, 1.0))
            } else {
                1.0
            };
            *value -= mean * left;
        }
        return;
    }
    let at = |time| samples_for(time, sample_rate).clamp(0, length as i64) as usize;
    let bounds: Vec<(usize, usize)> = steps
        .iter()
        .enumerate()
        .map(|(k, step)| match steps.get(k + 1) {
            Some(next) => (at(step.end), at(Micros(next.end.0 - next.glide.0))),
            None => (at(step.end), length),
        })
        .collect();
    let means: Vec<f64> = bounds
        .iter()
        .map(|&(from, to)| mean_in(drift, from, to))
        .collect();
    for (k, &(from, to)) in bounds.iter().enumerate() {
        let mean = means[k];
        for value in drift.iter_mut().take(to).skip(from) {
            *value -= mean;
        }
        if let Some(&(next_from, _)) = bounds.get(k + 1) {
            let next_mean = means[k + 1];
            let span = next_from as f64 - to as f64;
            for (i, value) in drift.iter_mut().enumerate().take(next_from).skip(to) {
                *value -= mean + (next_mean - mean) * rise((i - to) as f64 / span);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_note_comes_back_to_its_pitch() {
        const RATE: u32 = 1000;
        let mean = |x: &[f64]| x.iter().sum::<f64>() / x.len() as f64;
        for seed in 0..20 {
            let drawn = smooth_noise(60_000, RATE, seed_for(-1, seed), 2.5);
            let centred = |length: usize, settles| {
                let mut drift = drawn[..length].to_vec();
                centre_drift(&mut drift, RATE, &[], settles);
                drift
            };
            let long = centred(60_000, true);
            assert!(mean(&long[..800]).abs() < 1e-9, "{seed}");
            assert!(mean(&long[1600..]).abs() < 0.25, "{seed}");
            assert_eq!(long[..800], centred(60_000, false)[..800]);
            assert_eq!(long[..3000], centred(3000, true));
            assert_eq!(long[1600..], drawn[1600..]);
            let step = long.windows(2).map(|w| (w[1] - w[0]).abs());
            assert!(step.fold(0.0, f64::max) < 0.02, "{seed}");
        }
    }
}
