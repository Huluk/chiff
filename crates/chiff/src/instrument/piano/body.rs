//! The piano's body: its soundboard, and the shaping of what it radiates.

use core::f64::consts::PI;

use crate::math;
use crate::synth::body::{RESONANCES, Soundboard, swell_in};
use crate::synth::curve::{Curve, curve_at, duration_at};
use crate::synth::filters::{Biquad, butterworth, filter_all_in_place, filter_in_place};
use crate::synth::rise;
use crate::time::{Micros, samples_for};

/// The soundboard with its [`RESONANCES`] next to a direct path: the
/// recorded levels of the partials hold what else it does to them.
pub(super) fn soundboard(sample_rate: u32) -> Soundboard {
    let board = Soundboard::new(sample_rate, RESONANCES, None);
    Soundboard::of(sample_rate, board.resonators)
}

/// Lets the struck tone `sound` at `frequency` swell in, sooner the harder
/// it is struck.
///
/// Struck harder than mezzo-forte it is there sooner still: it starts louder,
/// and above [`AT_ONCE`] Hz nearly in full, as the first milliseconds of the
/// four grands' fortissimo do, as far as `at_once` says. What the strike moves
/// in the soundboard is heard with it.
pub(super) fn swell(sound: &mut [f64], frequency: f64, emphasis: f64, at_once: f64, rate: u32) {
    let hard = at_once * math::max(emphasis, 0.0);
    let (time, from) = swelling(frequency, emphasis, hard);
    if hard == 0.0 {
        return swell_in(sound, rate, time, from, None);
    }
    let count = sound.len().min(samples_for(time, rate) as usize);
    let mut high = sound[..count].to_vec();
    filter_in_place(butterworth(AT_ONCE, rate, true), &mut high);
    swell_in(sound, rate, time, from, None);
    for (i, (value, high)) in sound.iter_mut().zip(high).enumerate() {
        let missing = (1.0 - from) * (1.0 - rise(i as f64 / count as f64));
        *value += hard * missing * high;
    }
}

/// How long the struck tone at `frequency` takes to swell and the share of its
/// level it starts at, `hard` as [`swell`] has it.
fn swelling(frequency: f64, emphasis: f64, hard: f64) -> (Micros, f64) {
    let time = duration_at(SWELLS, frequency);
    let time = Micros((time.0 as f64 * 2f64.powf(-SOONER * emphasis)).round() as i64);
    (time, SWELL_FROM + (HARD_FROM - SWELL_FROM) * hard)
}

/// The gain of the struck tone at `frequency`, `seconds` after the hammer
/// touches the string, on which it stays for `contact` ms.
pub(super) fn gain_at(
    seconds: f64,
    frequency: f64,
    emphasis: f64,
    at_once: f64,
    contact: f64,
) -> f64 {
    let hard = at_once * math::max(emphasis, 0.0);
    let (time, from) = swelling(frequency, emphasis, hard);
    let up = |over: f64| rise(math::min(1.0, seconds / over));
    up(contact / 1e3) * (from + (1.0 - from) * up(time.0 as f64 / 1e6))
}

/// How long in ms the struck tone takes to swell to its full level,
/// starting at [`SWELL_FROM`] of it. Recorded (Steinway B, Iowa), it
/// jumps within 1 ms to 12–23 dB below and rises from 10 to 90 % in 6 ms
/// at C2, 12 at C3, 9 at C4, 8 at C5 and 5 at C6, the treble with it; at
/// once, it struck harder than a piano.
const SWELLS: &Curve = &[(36, 14.0), (48, 24.0), (60, 16.0), (72, 13.0), (84, 12.0)];

/// Share of its level at which the struck tone starts, −16 dB.
const SWELL_FROM: f64 = 0.15;

/// The same struck at an emphasis of 1.
const HARD_FROM: f64 = 0.45;

/// Above these Hz a hard strike starts at once.
const AT_ONCE: f64 = 1200.0;

/// All-passes from 250 Hz to 4 kHz that delay each partial differently,
/// by up to a few ms, as the many modes of a real soundboard do. Its
/// partials otherwise stay in step after the strike, and the bass clicks
/// once a period, twanging like a rubber band. Their quality falls with
/// [`DIFFUSIONS`] towards the treble, where they would slow the attack.
pub(super) fn diffuse(sound: &mut [f64], frequency: f64, rate: u32) {
    let q = curve_at(DIFFUSIONS, frequency);
    let diffusers: Vec<Biquad> = DIFFUSERS.iter().map(|&hz| all_pass(hz, q, rate)).collect();
    filter_all_in_place(&diffusers, sound);
}

/// Where the diffusers turn the phase, in Hz: drawn once, one in each 24th of
/// the four octaves from 250 Hz.
const DIFFUSERS: &[f64] = &[
    253.2, 305.4, 333.4, 373.9, 435.5, 490.0, 504.5, 618.8, 682.0, 707.5, 821.5, 991.2, 1086.2,
    1233.8, 1293.1, 1535.1, 1756.8, 1805.3, 2137.7, 2361.3, 2617.8, 2963.5, 3308.1, 3928.8,
];

const DIFFUSIONS: &Curve = &[(28, 5.0), (36, 4.0), (48, 2.0), (60, 0.7)];

/// By how many octaves the swell is shorter per unit of emphasis.
const SOONER: f64 = 0.6;

/// The hammer's hit, struck harder than mezzo-forte: what a push of
/// `contact` ms, as of felt, moves in the resonances of `board`, without the
/// push itself, dying away with them and by 1/e in [`HIT_FADE`].
pub(super) fn hit(board: &Soundboard, contact: f64, rate: u32) -> Vec<f64> {
    let mut push = vec![0.0; hit_samples(rate)];
    let width = (contact * f64::from(rate) / 1000.0) as usize + 1;
    for (i, value) in push.iter_mut().take(width).enumerate() {
        *value = rise(2.0 * i as f64 / width as f64);
    }
    let mut sound = board.radiate(&push);
    let fade = HIT_FADE * f64::from(rate) / 1000.0;
    for (i, (value, push)) in sound.iter_mut().zip(push).enumerate() {
        *value = (*value - push) * (-(i as f64) / fade).exp();
    }
    sound
}

/// How many samples a [`hit`] lasts at `rate`.
pub(super) fn hit_samples(rate: u32) -> usize {
    (HIT_LENGTH * f64::from(rate) / 1000.0) as usize + 1
}

/// In ms.
const HIT_FADE: f64 = 35.0;
const HIT_LENGTH: f64 = 300.0;

/// Second-order all-pass at `hz` with quality `q`: every frequency
/// passes at full level, those near `hz` delayed by about 2 `q` / (π
/// `hz`) s.
fn all_pass(hz: f64, q: f64, sample_rate: u32) -> Biquad {
    let w = 2.0 * PI * hz / f64::from(sample_rate);
    let alpha = w.sin() / (2.0 * q);
    let (cos, a0) = (w.cos(), 1.0 + alpha);
    Biquad {
        b0: (1.0 - alpha) / a0,
        b1: -2.0 * cos / a0,
        b2: 1.0,
        a1: -2.0 * cos / a0,
        a2: (1.0 - alpha) / a0,
    }
}
