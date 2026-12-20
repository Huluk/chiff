//! The piano's body: its soundboard, and the shaping of what it radiates.

use core::f64::consts::PI;

use crate::math;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::curve::{Curve, curve_at, duration_at};
use crate::synth::filters::{Biquad, butterworth, filter_in_place, magnitude_at, response_at};
use crate::synth::modal_string::{HIGHEST_PARTIAL, Modes, resonate};
use crate::synth::white_noise;
use crate::time::{Micros, samples_for};

/// Soundboard after Bank's parallel second-order filters: [`RESONATORS`]
/// resonators near log-spaced frequencies from [`LOWEST`] Hz to 10 kHz,
/// with constant quality [`Q`] and peak gains of random sign up to
/// [`RESONANCE`], next to the direct path. A second-order high-pass at
/// [`LOWEST`] Hz and low-pass at [`HIGHEST`] Hz shape the radiation,
/// fitted to a Steinway B; below [`LOWEST`] the board hardly radiates,
/// so it has no resonances there.
pub(super) struct Soundboard {
    sample_rate: u32,
    resonators: Vec<Biquad>,
    filters: [Biquad; 2],
}

const RESONATORS: u32 = 120;
const Q: f64 = 60.0;
const RESONANCE: f64 = 0.5;
const LOWEST: f64 = 160.0;
const HIGHEST: f64 = 2500.0;

impl Soundboard {
    pub(super) fn new(sample_rate: u32) -> Soundboard {
        let rate = f64::from(sample_rate);
        // parity: 3
        let mut random = Random::new(5);
        let mut resonators = Vec::new();
        for j in 0..RESONATORS {
            let place = (f64::from(j) + random.next_double()) / f64::from(RESONATORS);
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
            filters: [
                butterworth(LOWEST, sample_rate, true),
                butterworth(HIGHEST, sample_rate, false),
            ],
        }
    }

    /// Magnitude of the response at `hz`.
    pub(super) fn gain_at(&self, hz: f64) -> f64 {
        let mut gain = self.resonance_at(hz);
        for &filter in &self.filters {
            gain *= magnitude_at(filter, hz, self.sample_rate);
        }
        gain
    }

    /// Magnitude of the resonances with the direct path at `hz`, without
    /// the filters.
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
    /// jump by up to half in brightness and 9 dB in the fundamental, as
    /// their partials meet or miss a resonance.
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
        for &filter in &self.filters {
            filter_in_place(filter, &mut out);
        }
        out
    }
}

/// Shapes the `sound` radiated at `frequency` at `rate`: diffused, let
/// swell in, with the knock of the action for `seed` added.
pub(super) fn shape_body(sound: &mut [f64], frequency: f64, seed: u64, rate: u32) {
    diffuse(sound, frequency, rate);
    swell_in(sound, rate, duration_at(SWELLS, frequency), SWELL_FROM);
    add_knock(sound, frequency, seed, rate, curve_at(KNOCKS, frequency));
}

/// How long in ms the struck tone takes to swell to its full level,
/// starting at [`SWELL_FROM`] of it. Recorded (Steinway B, Iowa), it
/// jumps within 1 ms to 12–23 dB below and rises from 10 to 90 % in 6 ms
/// at C2, 12 at C3, 9 at C4, 8 at C5 and 5 at C6, the treble with it; at
/// once, it struck harder than a piano.
const SWELLS: &Curve = &[(36, 14.0), (48, 24.0), (60, 16.0), (72, 13.0), (84, 12.0)];

/// Share of its level at which the struck tone starts, −16 dB.
const SWELL_FROM: f64 = 0.15;

/// Knock of key, hammer and action against the note in dB, the first 30
/// ms of 120 Hz–1.5 kHz noise against the first 0.3 s of the note, after
/// the Steinway B: hardly heard in the bass. Its treble knocks nearly as
/// loud as the note, which sounded like a snare drum from about E4, as
/// the nearly sinusoidal treble masks little of it. Here it stays as
/// quiet as in the bass or quieter, its peaks about 20 dB below the
/// note's.
const KNOCKS: &Curve = &[(36, 22.0), (60, 25.0), (84, 27.0)];

/// All-passes from 250 Hz to 4 kHz that delay each partial differently,
/// by up to a few ms, as the many modes of a real soundboard do. Its
/// partials otherwise stay in step after the strike, and the bass clicks
/// once a period, twanging like a rubber band. Their quality falls with
/// [`DIFFUSIONS`] towards the treble, where they would slow the attack.
fn diffuse(sound: &mut [f64], frequency: f64, rate: u32) {
    let q = curve_at(DIFFUSIONS, frequency);
    // parity: 3
    let mut random = Random::new(7);
    for j in 0..DIFFUSERS {
        let t = (f64::from(j) + random.next_double()) / f64::from(DIFFUSERS);
        filter_in_place(all_pass(250.0 * math::pow(16.0, t), q, rate), sound);
    }
}

const DIFFUSERS: u32 = 24;

const DIFFUSIONS: &Curve = &[(28, 5.0), (36, 4.0), (48, 2.0), (60, 0.7)];

/// Lets `sound` at `rate` swell in: it starts at `from` of its level
/// and reaches it over `time` along a raised cosine.
fn swell_in(sound: &mut [f64], rate: u32, time: Micros, from: f64) {
    let length = sound.len().min(samples_for(time, rate) as usize);
    if length == 0 {
        return;
    }
    let high = 0.0;
    for (i, value) in sound[..length].iter_mut().enumerate() {
        // parity: 7
        let rise = 0.5 - 0.5 * math::cos(PI * i as f64 / length as f64);
        *value = high + (*value - high) * (from + (1.0 - from) * rise);
    }
}

/// Time constant of the knock's fade.
const KNOCK_FADE: Micros = Micros(60_000);

/// Adds a knock of the action to the start of `sound`, a note at
/// `frequency` at `rate`: noise from 120 Hz to 1.5 kHz, falling by 24
/// dB per octave above, rising within 1 ms and fading with a time
/// constant of [`KNOCK_FADE`], over its first 30 ms `level` dB below the
/// first 0.3 s of `sound`. The noise differs from pitch to pitch and
/// from seed to seed; at seed 0 it is Tontreffer's, which has no seed.
fn add_knock(sound: &mut [f64], frequency: f64, seed: u64, rate: u32, level: f64) {
    let sample_rate = f64::from(rate);
    let time = KNOCK_FADE.0 as f64 / 1e6;
    let length = sound.len().min((8.0 * time * sample_rate).round() as usize);
    let rise = sample_rate / 1000.0;
    // parity: 4
    // parity: 7
    // parity: 30
    let mut noise = white_noise(length, seed_for(seed_of(frequency), seed as i64));
    for (i, value) in noise.iter_mut().enumerate() {
        let i = i as f64;
        *value *= math::exp(-i / (time * sample_rate)) * if i < rise { i / rise } else { 1.0 };
    }
    filter_in_place(butterworth(120.0, rate, true), &mut noise);
    for _ in 0..2 {
        filter_in_place(butterworth(1500.0, rate, false), &mut noise);
    }
    let gain = from_db(-level) * rms_of(sound, (0.3 * sample_rate).round() as usize)
        / rms_of(&noise, (0.03 * sample_rate).round() as usize);
    for (value, &knock) in sound.iter_mut().zip(&noise) {
        *value += gain * knock;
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

/// Second-order all-pass at `hz` with quality `q`: every frequency
/// passes at full level, those near `hz` delayed by about 2 `q` / (π
/// `hz`) s.
fn all_pass(hz: f64, q: f64, sample_rate: u32) -> Biquad {
    let w = 2.0 * PI * hz / f64::from(sample_rate);
    let alpha = math::sin(w) / (2.0 * q);
    let (cos, a0) = (math::cos(w), 1.0 + alpha);
    Biquad {
        b0: (1.0 - alpha) / a0,
        b1: -2.0 * cos / a0,
        b2: 1.0,
        a1: -2.0 * cos / a0,
        a2: (1.0 - alpha) / a0,
    }
}
