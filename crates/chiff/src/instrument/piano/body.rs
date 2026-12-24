//! The piano's body: its soundboard, and the shaping of what it radiates.

use core::f64::consts::PI;

use crate::math;
use crate::random::Random;
use crate::synth::body::{Burst, Soundboard, swell_in};
use crate::synth::curve::{Curve, curve_at, duration_at};
use crate::synth::filters::{Biquad, butterworth, filter_all_in_place, filter_in_place};
use crate::synth::rise;
use crate::time::{Micros, samples_for};

/// The soundboard with [`RESONATORS`] resonances next to a direct path: the
/// recorded levels of the partials hold what else it does to them.
pub(super) fn soundboard(sample_rate: u32) -> Soundboard {
    let board = Soundboard::new(sample_rate, RESONATORS, None);
    Soundboard::of(sample_rate, board.resonators)
}

const RESONATORS: u32 = 120;

/// Lets the struck tone `sound` at `frequency` swell in, sooner the harder
/// it is struck.
///
/// Struck harder than mezzo-forte it is there sooner still: it starts louder,
/// and above [`AT_ONCE`] Hz nearly in full, as the first milliseconds of the
/// four grands' fortissimo do. What the strike moves in the soundboard is
/// heard with it.
pub(super) fn swell(sound: &mut [f64], frequency: f64, emphasis: f64, rate: u32) {
    let time = duration_at(SWELLS, frequency);
    let time = Micros((time.0 as f64 * math::pow(2.0, -SOONER * emphasis)).round() as i64);
    let hard = math::max(emphasis, 0.0);
    let from = SWELL_FROM + (HARD_FROM - SWELL_FROM) * hard;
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

/// How far the knock of the note at `hz` lies below it, in dB: the harder it
/// is struck, the louder the knock.
pub(super) fn knock_level(hz: f64, emphasis: f64) -> f64 {
    curve_at(KNOCKS, hz) - LOUDER * emphasis
}

/// How much louder the knock is against the note per unit of emphasis, in dB.
/// Recorded, that part of the knock keeps its place below the note at any
/// strength; as that was barely heard, it is louder here.
const LOUDER: f64 = 4.0;

/// By how many octaves the swell is shorter per unit of emphasis.
const SOONER: f64 = 0.6;

/// The hammer's hit, struck harder than mezzo-forte: what a push of
/// `contact` ms, as of felt, moves in the resonances of `board`, without the
/// push itself, dying away with them and by 1/e in [`HIT_FADE`].
pub(super) fn hit(board: &Soundboard, contact: f64, rate: u32) -> Vec<f64> {
    let samples = |ms: f64| (ms * f64::from(rate) / 1000.0) as usize + 1;
    let mut push = vec![0.0; samples(HIT_LENGTH)];
    let width = samples(contact);
    for (i, value) in push.iter_mut().take(width).enumerate() {
        *value = rise(2.0 * i as f64 / width as f64);
    }
    let mut sound = board.radiate(&push);
    let fade = HIT_FADE * f64::from(rate) / 1000.0;
    for (i, (value, push)) in sound.iter_mut().zip(push).enumerate() {
        *value = (*value - push) * math::exp(-(i as f64) / fade);
    }
    sound
}

/// In ms.
const HIT_FADE: f64 = 35.0;
const HIT_LENGTH: f64 = 300.0;

/// How far the hit lies below the note in dB at an emphasis of 1, its first
/// 30 ms against the note's first 0.3 s, near the four grands' fortissimo.
pub(super) const HITS: &Curve = &[(36, 12.0), (60, 9.0), (84, 10.0)];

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
