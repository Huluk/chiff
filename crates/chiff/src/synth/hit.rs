//! Hits of damped partials and band noise, rendered whole at hit
//! loudness.

use core::f64::consts::{PI, SQRT_2};

use super::filters::{butterworth, filter_in_place, one_pole_low_pass};
use super::loudness::{MAX_PEAK, loudest_of};
use super::rise;
use crate::math;
use crate::random::seed_for;
use crate::renderer::Scratch;
use crate::signal::{from_db, peak_of, rms_of};
use crate::time::{Micros, samples_for};

/// Loudness in LUFS a plain hit is set to over [`HIT_WINDOW`] from its
/// start; an accented one lies [`HitTable::accent_db`] above.
const HIT_LOUDNESS: f64 = -30.0;

/// The window a hit's loudness is measured over: the hit, then silence.
const HIT_WINDOW: Micros = Micros(400_000);

/// How long a hit takes to rise, in a raised cosine.
const HIT_ATTACK: Micros = Micros(300);

/// How long a hit fades out to 0 at its end, in a raised cosine.
const HIT_FADE: Micros = Micros(10_000);

/// A partial of a hit: `hz`, `amplitude` against the first partial's,
/// fading to 1/e every `decay`.
pub(crate) struct HitPartial {
    pub(crate) hz: f64,
    pub(crate) amplitude: f64,
    pub(crate) decay: Micros,
}

/// The noise at the start of a hit: from `low_hz` to `high_hz`, its RMS
/// at first `amplitude` times the first partial's, fading to 1/e every
/// `decay`. None where `low_hz` is 0.
pub(crate) struct HitNoise {
    pub(crate) decay: Micros,
    pub(crate) low_hz: f64,
    pub(crate) high_hz: f64,
    pub(crate) amplitude: f64,
}

/// An early reflection: a copy of the hit `delay` late, `level_db` below
/// it, darkened by a one-pole low-pass at `low_pass_hz`.
pub(crate) struct HitReflection {
    pub(crate) delay: Micros,
    pub(crate) level_db: f64,
    pub(crate) low_pass_hz: f64,
}

/// How a hit sounds: damped `partials` and a band of `noise`, all of it
/// `length` long and ending at 0, the noise drawn from `seed`. An
/// accented hit is `accent_db` louder, its partials from an octave above
/// the first up and its noise `bright_db` stronger, all partials
/// `accent_ratio` higher. `reflections` of the whole hit lie within
/// `length`. Each partial starts at phase 0, or where `without_dc` at the
/// phase that leaves it without DC.
pub(crate) struct HitTable {
    pub(crate) partials: &'static [HitPartial],
    pub(crate) noise: HitNoise,
    pub(crate) length: Micros,
    pub(crate) seed: i64,
    pub(crate) accent_db: f64,
    pub(crate) bright_db: f64,
    pub(crate) accent_ratio: f64,
    pub(crate) reflections: &'static [HitReflection],
    pub(crate) without_dc: bool,
}

/// Appends a hit of `table` at `rate` to `out`, accented or not, its
/// noise varied by `seed`; returns how many samples it appended.
/// Partials at or above 0.45 of the rate are left out, and the noise where
/// none of its band lies below that. Set to [`HIT_LOUDNESS`] over
/// [`HIT_WINDOW`], its peak at most [`MAX_PEAK`].
pub(crate) fn render(
    table: &HitTable,
    accented: bool,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    // parity: 7
    let bright = if accented {
        from_db(table.bright_db)
    } else {
        1.0
    };
    let ratio = if accented { table.accent_ratio } else { 1.0 };
    let n = samples_for(table.length, rate) as usize;
    let mut x = vec![0.0; n];
    let top = 0.45 * f64::from(rate);
    let attack = samples_for(HIT_ATTACK, rate).max(1) as usize;
    let octave = 2.0 * table.partials[0].hz;
    let mut envelope = vec![0.0; n];
    for partial in table.partials {
        if partial.hz * ratio >= top {
            continue;
        }
        let turn = 2.0 * PI * partial.hz * ratio / f64::from(rate);
        let fall = fall(partial.decay, rate);
        let mut level = if partial.hz >= octave {
            partial.amplitude * bright
        } else {
            partial.amplitude
        };
        for value in envelope.iter_mut() {
            *value = level;
            level *= fall;
        }
        let phase = if table.without_dc {
            phase_without_dc(&envelope, turn, attack)
        } else {
            0.0
        };
        for (j, (value, &level)) in x.iter_mut().zip(&envelope).enumerate() {
            *value += level * math::sin(turn * j as f64 + phase);
        }
    }
    for (j, value) in x.iter_mut().take(attack).enumerate() {
        *value *= rise(j as f64 / attack as f64);
    }
    add_noise(&mut x, table, bright, top, attack, seed, rate);
    if !table.reflections.is_empty() {
        let dry = x.clone();
        for reflection in table.reflections {
            let mut copy = dry.clone();
            filter_in_place(one_pole_low_pass(reflection.low_pass_hz, rate), &mut copy);
            let gain = from_db(reflection.level_db);
            let late = samples_for(reflection.delay, rate) as usize;
            for j in late..n {
                x[j] += gain * copy[j - late];
            }
        }
    }
    let fade = n.min(samples_for(HIT_FADE, rate) as usize);
    for j in 0..fade {
        x[n - 1 - j] *= rise(j as f64 / fade as f64);
    }
    let mut window = x.clone();
    window.resize(n.max(samples_for(HIT_WINDOW, rate) as usize), 0.0);
    let loudest = loudest_of(&window, rate, &mut scratch.values);
    let peak = peak_of(&x);
    let target = HIT_LOUDNESS + if accented { table.accent_db } else { 0.0 };
    let gain = if !loudest.is_finite() || peak == 0.0 {
        1.0
    } else {
        math::min(from_db(target - loudest), MAX_PEAK / peak)
    };
    out.extend(x.iter().map(|&v| (v * gain) as f32));
    n
}

/// Adds the band noise of `table` to `x`, rising over `attack` samples
/// as the partials do, its band cut at `top`, stronger by `bright`.
fn add_noise(
    x: &mut [f64],
    table: &HitTable,
    bright: f64,
    top: f64,
    attack: usize,
    seed: u64,
    rate: u32,
) {
    let noise = &table.noise;
    let n = x.len();
    let high_hz = math::min(noise.high_hz, top);
    let band = noise.low_hz > 0.0 && noise.low_hz < high_hz;
    let mut stick = if band {
        // parity: 90
        steady_noise(n, seed_for(table.seed, seed as i64))
    } else {
        vec![0.0; n]
    };
    if band {
        filter_in_place(butterworth(noise.low_hz, rate, true), &mut stick);
        filter_in_place(butterworth(high_hz, rate, false), &mut stick);
    }
    let rms = rms_of(&stick, n);
    let fall = fall(noise.decay, rate);
    let first = table.partials[0].amplitude / SQRT_2;
    let mut level = if rms == 0.0 {
        0.0
    } else {
        noise.amplitude * first * bright / rms
    };
    // parity: 7
    for (j, (value, &s)) in x.iter_mut().zip(&stick).enumerate() {
        *value += s * level * rise(math::min(1.0, j as f64 / attack as f64));
        level *= fall;
    }
}

/// The phase at which a partial turning `turn` radians a sample, as loud
/// as `envelope` and rising over `attack` samples, sums to 0.
fn phase_without_dc(envelope: &[f64], turn: f64, attack: usize) -> f64 {
    // parity: 7
    let (mut sine, mut cosine) = (0.0, 0.0);
    for (j, &level) in envelope.iter().enumerate() {
        let level = level
            * if j < attack {
                rise(j as f64 / attack as f64)
            } else {
                1.0
            };
        sine += level * math::sin(turn * j as f64);
        cosine += level * math::cos(turn * j as f64);
    }
    math::atan2(-sine, cosine)
}

/// What a level decaying to 1/e every `decay` is multiplied by each
/// sample at `rate`.
fn fall(decay: Micros, rate: u32) -> f64 {
    // parity: 7
    math::exp(-1e6 / (decay.0 * i64::from(rate)) as f64)
}

/// `length` values from −1 to 1 of a 32-bit xorshift from `seed`'s low
/// 32 bits (1 where they are 0), the same on every platform.
fn steady_noise(length: usize, seed: i64) -> Vec<f64> {
    let mut state = seed as u32;
    if state == 0 {
        state = 1;
    }
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            f64::from(state) / 2_147_483_648.0 - 1.0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_steady_noise() {
        let noise = steady_noise(1000, 1);
        assert_eq!(noise, steady_noise(1000, 1 + (1 << 32)));
        assert_eq!(steady_noise(3, 0), steady_noise(3, 1));
        assert_ne!(noise, steady_noise(1000, 2));
        assert_eq!(noise[0], f64::from(270_369u32) / 2_147_483_648.0 - 1.0);
        assert!(noise.iter().all(|x| (-1.0..1.0).contains(x)));
    }
}
