//! The piano's body: its soundboard, and the shaping of what it radiates.

use core::f64::consts::PI;

use crate::math;
use crate::random::Random;
use crate::synth::body::{Burst, Soundboard, swell_in};
use crate::synth::curve::{Curve, curve_at, duration_at};
use crate::synth::filters::{Biquad, filter_all_in_place};
use crate::time::Micros;

/// The soundboard with [`RESONATORS`] resonators and a second-order
/// low-pass at [`HIGHEST`] Hz, fitted to a Steinway B.
pub(super) fn soundboard(sample_rate: u32) -> Soundboard {
    Soundboard::new(sample_rate, RESONATORS, Some(HIGHEST))
}

const RESONATORS: u32 = 120;
const HIGHEST: f64 = 2500.0;

/// Shapes the `sound` radiated at `frequency` at `rate`: diffused, let
/// swell in, with the knock of the action for `seed` added; returns the
/// knock's gain.
pub(super) fn shape_body(sound: &mut [f64], frequency: f64, seed: u64, rate: u32) -> f64 {
    diffuse(sound, frequency, rate);
    swell(sound, frequency, rate);
    add_knock(sound, frequency, seed, rate, curve_at(KNOCKS, frequency))
}

/// Lets the struck tone `sound` at `frequency` swell in.
pub(super) fn swell(sound: &mut [f64], frequency: f64, rate: u32) {
    let time = duration_at(SWELLS, frequency);
    swell_in(sound, rate, time, SWELL_FROM, None);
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
pub(super) fn diffuse(sound: &mut [f64], frequency: f64, rate: u32) {
    let q = curve_at(DIFFUSIONS, frequency);
    // parity: 3
    let mut random = Random::new(7);
    let diffusers: Vec<Biquad> = (0..DIFFUSERS)
        .map(|j| {
            let t = (f64::from(j) + random.next_double()) / f64::from(DIFFUSERS);
            all_pass(250.0 * math::pow(16.0, t), q, rate)
        })
        .collect();
    filter_all_in_place(&diffusers, sound);
}

const DIFFUSERS: u32 = 24;

const DIFFUSIONS: &Curve = &[(28, 5.0), (36, 4.0), (48, 2.0), (60, 0.7)];

/// The knock of key, hammer and action: noise from 120 Hz to 1.5 kHz.
pub(super) const KNOCK: Burst = Burst {
    lowest: 120.0,
    highest: 1500.0,
    fade: Micros(60_000),
};

/// Adds a knock of the action to the start of `sound`, a note at
/// `frequency` at `rate`: [`KNOCK`], over its first 30 ms `level` dB
/// below the first 0.3 s of `sound`. The noise differs from pitch to
/// pitch and from seed to seed; at seed 0 it is Tontreffer's, which has
/// no seed. Returns the noise's gain.
fn add_knock(sound: &mut [f64], frequency: f64, seed: u64, rate: u32, level: f64) -> f64 {
    // parity: 30
    let (noise, gain) = KNOCK.noise(sound, frequency, seed, rate, level);
    for (value, &knock) in sound.iter_mut().zip(&noise) {
        *value += gain * knock;
    }
    gain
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
