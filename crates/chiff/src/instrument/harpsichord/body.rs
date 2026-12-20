//! The harpsichord's body: its soundboard, the swell of the plucked tone
//! and the thud of key and jack.

use core::f64::consts::PI;

use crate::math;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::filters::{Biquad, butterworth, filter_in_place, magnitude_at, response_at};
use crate::synth::modal_string::{HIGHEST_PARTIAL, Modes, resonate};
use crate::synth::white_noise;
use crate::time::{Micros, samples_for};

/// Soundboard after Bank's parallel second-order filters: resonators near
/// log-spaced frequencies from [`LOWEST`] Hz to 10 kHz, with constant
/// quality [`Q`] and peak gains of random sign up to [`RESONANCE`], next
/// to the direct path. A second-order high-pass at [`LOWEST`] Hz shapes
/// the radiation; below it the board hardly radiates, so it has no
/// resonances there. Tontreffer's `Soundboard` without its low-pass.
pub(super) struct Soundboard {
    sample_rate: u32,
    resonators: Vec<Biquad>,
    high_pass: Biquad,
}

const RESONATORS: u32 = 120;
const Q: f64 = 60.0;
const RESONANCE: f64 = 0.5;
const LOWEST: f64 = 160.0;

impl Soundboard {
    /// The board with its [`RESONATORS`] resonances.
    pub(super) fn new(sample_rate: u32) -> Soundboard {
        Soundboard::with(sample_rate, RESONATORS)
    }

    /// The board without resonances: the direct path and the high-pass,
    /// for partials above them.
    pub(super) fn direct(sample_rate: u32) -> Soundboard {
        Soundboard::with(sample_rate, 0)
    }

    fn with(sample_rate: u32, count: u32) -> Soundboard {
        let rate = f64::from(sample_rate);
        // parity: 3
        let mut random = Random::new(5);
        let mut resonators = Vec::new();
        for j in 0..count {
            let place = (f64::from(j) + random.next_double()) / f64::from(count);
            let hz = LOWEST * math::pow(10_000.0 / LOWEST, place);
            let size = RESONANCE * (0.5 + 0.5 * random.next_double());
            let peak = size * if random.next_bool() { 1.0 } else { -1.0 };
            if hz < HIGHEST_PARTIAL * rate {
                resonators.push(resonator(hz, hz / Q, sample_rate, peak));
            }
        }
        Soundboard {
            sample_rate,
            resonators,
            high_pass: butterworth(LOWEST, sample_rate, true),
        }
    }

    /// Magnitude of the response at `hz`.
    pub(super) fn gain_at(&self, hz: f64) -> f64 {
        let mut gain = self.resonance_at(hz);
        gain *= magnitude_at(self.high_pass, hz, self.sample_rate);
        gain
    }

    /// Magnitude of the resonances with the direct path at `hz`, without
    /// the high-pass.
    fn resonance_at(&self, hz: f64) -> f64 {
        let (mut re, mut im) = (1.0, 0.0);
        for &r in &self.resonators {
            let (r_re, r_im) = response_at(r, hz, self.sample_rate);
            re += r_re;
            im += r_im;
        }
        math::sqrt(re * re + im * im)
    }

    /// Halves in dB how far the resonances raise or lower the partials of
    /// `modes`, which they still ring through. Otherwise neighbouring notes
    /// jump in brightness and in the fundamental, as their partials meet
    /// or miss a resonance.
    pub(super) fn even(&self, modes: &mut Modes) {
        let rate = f64::from(self.sample_rate);
        for k in 0..modes.len() {
            if modes.hz[k] < HIGHEST_PARTIAL * rate {
                modes.bridge[k] /= math::sqrt(self.resonance_at(modes.hz[k]));
            }
        }
    }

    /// Sound radiated by `force` on the bridge.
    pub(super) fn radiate(&self, force: &[f64]) -> Vec<f64> {
        let column = |of: fn(&Biquad) -> f64| self.resonators.iter().map(of).collect::<Vec<f64>>();
        let mut out = force.to_vec();
        // parity: 7
        let direct = vec![1.0; self.resonators.len()];
        resonate(
            force,
            &mut out,
            &column(|r| r.a1),
            &column(|r| r.a2),
            &column(|r| r.b0),
            &direct,
            0,
        );
        filter_in_place(self.high_pass, &mut out);
        out
    }
}

/// A resonance at `hz` with `bandwidth` in Hz and a gain of about
/// `peak` at `hz`.
fn resonator(hz: f64, bandwidth: f64, sample_rate: u32, peak: f64) -> Biquad {
    let rate = f64::from(sample_rate);
    let r = math::exp(-PI * bandwidth / rate);
    let theta = 2.0 * PI * hz / rate;
    let (a1, a2) = (-2.0 * r * math::cos(theta), r * r);
    Biquad {
        b0: peak * (1.0 - r) * 2.0 * math::sin(theta),
        b1: 0.0,
        b2: 0.0,
        a1,
        a2,
    }
}

/// Share of its level at which the body of the plucked tone starts,
/// −20 dB.
const SWELL_FROM: f64 = 0.1;

/// Hz above which the click of the quill starts at once, not swelling.
const SWELL_ABOVE: f64 = 2000.0;

/// Lets `sound` at `rate` swell in below [`SWELL_ABOVE`]: that part
/// starts at [`SWELL_FROM`] of its level and reaches it over `time` along
/// a raised cosine; the part above starts at once.
pub(super) fn swell_in(sound: &mut [f64], rate: u32, time: Micros) {
    let length = sound.len().min(samples_for(time, rate) as usize);
    if length == 0 {
        return;
    }
    let mut high = sound[..length].to_vec();
    filter_in_place(butterworth(SWELL_ABOVE, rate, true), &mut high);
    for (i, value) in sound[..length].iter_mut().enumerate() {
        // parity: 7
        let rise = 0.5 - 0.5 * math::cos(PI * i as f64 / length as f64);
        *value = high[i] + (*value - high[i]) * (SWELL_FROM + (1.0 - SWELL_FROM) * rise);
    }
}

/// Hz from which the thud's noise rises.
const THUD_LOWEST: f64 = 25.0;

/// Hz above which the thud's noise falls by 24 dB per octave.
const THUD_HIGHEST: f64 = 500.0;

/// Time constant of the thud's fade.
const THUD_FADE: Micros = Micros(100_000);

/// Adds the thud of key and jack to the start of `sound`, a note at
/// `frequency` at `rate`: noise from [`THUD_LOWEST`] to
/// [`THUD_HIGHEST`] Hz, falling by 24 dB per octave above, rising within
/// 1 ms and fading with a time constant of [`THUD_FADE`], over its first
/// 30 ms `level` dB below the first 0.3 s of `sound`. The noise differs
/// from pitch to pitch and from seed to seed; at seed 0 it is
/// Tontreffer's, which has no seed. A note of one sample has no thud.
pub(super) fn add_thud(sound: &mut [f64], frequency: f64, seed: u64, rate: u32, level: f64) {
    let sample_rate = f64::from(rate);
    let time = THUD_FADE.0 as f64 / 1e6;
    let length = sound.len().min((8.0 * time * sample_rate).round() as usize);
    let rise = sample_rate / 1000.0;
    // parity: 4
    // parity: 7
    // parity: 50
    let mut noise = white_noise(length, seed_for(seed_of(frequency), seed as i64));
    for (i, value) in noise.iter_mut().enumerate() {
        let i = i as f64;
        *value *= math::exp(-i / (time * sample_rate)) * if i < rise { i / rise } else { 1.0 };
    }
    filter_in_place(butterworth(THUD_LOWEST, rate, true), &mut noise);
    for _ in 0..2 {
        filter_in_place(butterworth(THUD_HIGHEST, rate, false), &mut noise);
    }
    let gain = from_db(-level) * rms_of(sound, (0.3 * sample_rate).round() as usize)
        / rms_of(&noise, (0.03 * sample_rate).round() as usize);
    // parity: 54
    if !gain.is_finite() {
        return;
    }
    for (value, &thud) in sound.iter_mut().zip(&noise) {
        *value += gain * thud;
    }
}
