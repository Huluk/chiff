//! Plucked strings on the guitar's body, held and let go.

use core::f64::consts::PI;

use crate::instrument::GuitarAttack;
use crate::math::{self, note_of};
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::body::Burst;
use crate::synth::curve::{Curve, curve_at};
use crate::synth::filters::{butterworth, filter_in_place};
use crate::synth::let_go::{Ringing, Swing, damping};
use crate::synth::modal_string::{HIGHEST_PARTIAL, spread_shape};
use crate::synth::{TAPS, double_rate, render_rate, rise, white_noise};
use crate::time::{Micros, samples_for};

use super::body::Body;
use super::kinds::{GuitarString, Kind, Response, db_at};

/// One string plucked.
pub(super) struct Stroke {
    /// Its place in [`Kind::strings`].
    pub(super) string: usize,
    pub(super) hz: f64,
    pub(super) start: Micros,
    pub(super) attack: GuitarAttack,
    /// Whether the hand passes on to other strings.
    pub(super) strummed: bool,
    pub(super) emphasis: f64,
    pub(super) gain: f64,
    /// Where it is plucked, against [`Kind::reach`].
    pub(super) place: f64,
}

/// How an emphasis of 1 and of −1 change the partials' starting levels, in
/// dB over Hz: about the means of the steel-string guitar's loud and soft
/// notes against its middle ones (Meta) and of the archtop's four strengths
/// (Shinyguitar); the classical guitar's fortissimo (Iowa) lies near them.
const STRONG: &Response = &[
    (300.0, 0.0),
    (600.0, 1.0),
    (1000.0, 2.0),
    (1600.0, 4.5),
    (2500.0, 5.0),
    (4000.0, 7.0),
    (6500.0, 9.0),
];
const GENTLE: &Response = &[
    (300.0, 0.0),
    (600.0, -5.5),
    (1000.0, -8.0),
    (1600.0, -9.5),
    (2500.0, -10.5),
    (6500.0, -11.5),
];

/// How much louder a pick's tick or a finger's rustle is against the string
/// per unit of emphasis, in dB.
const NOISIER: f64 = 3.0;

/// Up to this partial, and below [`TWO_BELOW`] Hz, a partial falls in two
/// parts: the string swinging towards the body, and along it, a little out
/// of tune with the first, more softly and longer. Recorded, the slower
/// part starts 9 dB below the whole and falls at 0.65 of the rate at which
/// the whole falls by its first 15 dB.
const TWO_UP_TO: u32 = 20;
const TWO_BELOW: f64 = 5000.0;
const ALONG: f64 = 0.355;
const TOWARDS: f64 = 0.935;
const ALONG_LOSS: f64 = 0.65;
const TOWARDS_LOSS: f64 = 1.12;

/// How far the two parts lie apart at most in cents, a half to all of it.
const APART: f64 = 0.35;

/// The low partials reach the ear later than the high ones, as many modes of
/// a body delay them: by up to [`LATE`] s, half of it at [`LATE_AT`] Hz.
/// All at once, the string clicks once a period.
const LATE: f64 = 0.004;
const LATE_AT: f64 = 500.0;

/// The most partials a string has.
const PARTIALS: u32 = 160;

/// How long the strings, damped, take to fall to 1/e, in s: between the
/// recorded releases of Shinyguitar.
const DAMPED: &Curve = &[(40, 0.042), (52, 0.032), (64, 0.022), (84, 0.014)];

/// The hand on the strings as it damps them, 38 dB below the note's first
/// 0.3 s.
const HAND: Burst = Burst {
    lowest: 300.0,
    highest: 4000.0,
    fade: Micros(18_000),
};
const HAND_LEVEL: f64 = 38.0;
const HAND_SEED: u64 = 0x6861_6e64;

/// Strings of a guitar, plucked.
pub(super) struct Played {
    sample_rate: u32,
    rate: u32,
    body: Body,
    strings: Vec<Plucked>,
}

/// A string from the sample on at which it slips off the finger or the
/// pick, over `slip` samples, with the noise of either from `noise_at` on.
struct Plucked {
    hz: f64,
    start: usize,
    slip: usize,
    swings: Vec<Swing>,
    force: f64,
    noise_at: usize,
    noise: Vec<f64>,
}

impl Played {
    pub(super) fn new(kind: &Kind, strokes: &[Stroke], seed: u64, sample_rate: u32) -> Played {
        let rate = render_rate(sample_rate);
        let body = Body::new(kind.modes, rate);
        let strings = strokes
            .iter()
            .map(|stroke| Plucked::new(kind, &body, stroke, seed, rate))
            .collect();
        Played {
            sample_rate,
            rate,
            body,
            strings,
        }
    }

    fn times(&self) -> usize {
        (self.sample_rate / self.rate) as usize
    }

    fn at_full_rate(&self, sound: Vec<f64>) -> Vec<f64> {
        if self.times() == 2 {
            double_rate(&sound)
        } else {
            sound
        }
    }

    /// The sound for `length`, the strings damped `end` before that.
    pub(super) fn sound(&self, length: Micros, end: Micros, seed: u64) -> Vec<f64> {
        let count = samples_for(length, self.rate) as usize;
        let end = (samples_for(end, self.rate) as usize).min(count / 2);
        let damped = count - end;
        let mut sound = self.body.board.radiate(&self.force(count, damped));
        self.add_hand(&mut sound, damped, seed);
        self.at_full_rate(sound)
    }

    /// `count` samples at the full rate from sample `at` on, where the
    /// strings are damped; `noise` seeds the hand's.
    pub(super) fn let_go(&self, at: usize, count: usize, seed: u64) -> Vec<f64> {
        let times = self.times();
        // Damped a little after `at`, where the interpolation to the full
        // rate no longer reaches back before it.
        let damped = at.div_ceil(times) + TAPS;
        let until = (at + count).div_ceil(times) + TAPS;
        let from = (at / times).saturating_sub(TAPS + 1);
        let settled = self.settled();
        let (from, mut sound) = if from < settled {
            (0, self.body.board.radiate(&self.force(until, damped)))
        } else {
            (from, self.ringing_on(settled, from, until, damped))
        };
        let level = self
            .body
            .board
            .radiate(&self.force(self.loud(), usize::MAX));
        self.add_hand_against(&mut sound[damped - from..], &level, seed);
        let start = at - times * from;
        self.at_full_rate(sound)[start..start + count].to_vec()
    }

    /// The first sample from which all strings ring freely.
    fn settled(&self) -> usize {
        let ends = self
            .strings
            .iter()
            .map(|s| (s.start + s.slip).max(s.noise_at + s.noise.len()));
        ends.max().unwrap_or(0)
    }

    /// The samples of a note's first 0.3 s.
    fn loud(&self) -> usize {
        samples_for(Micros(300_000), self.rate) as usize
    }

    fn add_hand(&self, sound: &mut [f64], damped: usize, seed: u64) {
        let (note, end) = sound.split_at_mut(damped);
        self.add_hand_against(end, &note[..note.len().min(self.loud())], seed);
    }

    /// Adds the hand's noise to `end`, its level that of a hand on `note`.
    fn add_hand_against(&self, end: &mut [f64], note: &[f64], seed: u64) {
        let Some(string) = self.strings.first() else {
            return;
        };
        let seed = seed ^ HAND_SEED;
        let (noise, gain) = HAND.noise(note, string.hz, seed, self.rate, HAND_LEVEL);
        for (value, noise) in end.iter_mut().zip(noise) {
            *value += gain * noise;
        }
    }

    /// The force on the bridge for `count` samples, damped from sample
    /// `damped` on.
    fn force(&self, count: usize, damped: usize) -> Vec<f64> {
        let mut force = vec![0.0; count];
        for string in &self.strings {
            string.pull(&mut force, damped, self.rate);
        }
        force
    }

    /// The sound from sample `from` to `until`, the strings, free since
    /// `settled`, damped from `damped` on: found without rendering up to it.
    fn ringing_on(&self, settled: usize, from: usize, until: usize, damped: usize) -> Vec<f64> {
        let board = &self.body.board;
        let mut states = board.states_after(&self.force(settled, usize::MAX));
        let mut force = vec![0.0; until - from];
        let mut sum = vec![(0.0, 0.0); states.len()];
        for string in &self.strings {
            let swings = string
                .swings
                .iter()
                .map(|s| s.later(settled - string.start));
            let free = Ringing::free(swings.collect(), core::mem::take(&mut states));
            let fall = string.damping(self.rate);
            let ringing = free.force(from - settled, until - from, damped - settled, fall);
            for (value, more) in force.iter_mut().zip(ringing) {
                *value += more;
            }
            for (state, more) in sum.iter_mut().zip(free.board_before(board, from - settled)) {
                *state = (state.0 + more.0, state.1 + more.1);
            }
        }
        board.radiate_from(&force, &sum)
    }
}

impl Plucked {
    fn new(kind: &Kind, body: &Body, stroke: &Stroke, seed: u64, rate: u32) -> Plucked {
        let swings = swings(kind, body, stroke, rate);
        let force = math::sqrt(swings.iter().map(|s| s.size() * s.size()).sum::<f64>() / 2.0);
        let samples = |time: i64| samples_for(Micros(time), rate) as usize;
        let start = samples(stroke.start.0);
        let seed = seed_for(seed_of(stroke.hz), seed as i64);
        let touch = touch(kind, stroke.attack);
        let level = force * from_db(NOISIER * stroke.emphasis - touch.noise);
        // Times in µs: resting on the string or pushing it aside, slipping
        // off it.
        let (rest, slip) = match (stroke.attack, stroke.strummed) {
            (GuitarAttack::Pick, false) => (2000, 300),
            (GuitarAttack::Pick, true) => (0, 300),
            (GuitarAttack::Finger, false) => (8000, 1500),
            (GuitarAttack::Finger, true) => (6000, 2000),
        };
        let (noise_at, noise) = match stroke.attack {
            GuitarAttack::Pick => (start + samples(rest), tick(rate, level, seed)),
            GuitarAttack::Finger => (start, rustle(samples(rest), rate, level, seed)),
        };
        Plucked {
            hz: stroke.hz,
            start: start + samples(rest),
            slip: samples(slip),
            swings,
            force,
            noise_at,
            noise,
        }
    }

    fn damping(&self, rate: u32) -> f64 {
        damping(curve_at(DAMPED, self.hz), rate)
    }

    /// Adds its force to `bridge`, damped from sample `damped` on.
    fn pull(&self, bridge: &mut [f64], damped: usize, rate: u32) {
        for (value, noise) in bridge.iter_mut().skip(self.noise_at).zip(&self.noise) {
            *value += noise;
        }
        let Some(bridge) = bridge.get_mut(self.start..) else {
            return;
        };
        let mut force = vec![0.0; bridge.len()];
        let damped = damped.saturating_sub(self.start);
        let inaudible = 1e-6 * self.force;
        Swing::add_all(
            &self.swings,
            &mut force,
            damped,
            self.damping(rate),
            inaudible,
        );
        for (i, value) in force.iter_mut().take(self.slip).enumerate() {
            *value *= rise(i as f64 / self.slip as f64);
        }
        for (value, force) in bridge.iter_mut().zip(force) {
            *value += force;
        }
    }
}

fn touch(kind: &Kind, attack: GuitarAttack) -> super::kinds::Touch {
    match attack {
        GuitarAttack::Finger => kind.finger,
        GuitarAttack::Pick => kind.pick,
    }
}

/// A partial of a string: its number, its frequency against the string's
/// pitch, and its force as it starts.
struct Partial {
    n: u32,
    ratio: f64,
    force: f64,
    loss: f64,
}

/// The string's partials as they swing once it is let go, those that lose
/// their force the slowest first.
fn swings(kind: &Kind, body: &Body, stroke: &Stroke, rate: u32) -> Vec<Swing> {
    let string = &kind.strings[stroke.string];
    let fret = math::max(0.0, note_of(stroke.hz) - string.open);
    let share = kind.reach * stroke.place / (0.65 * math::pow(2.0, -fret / 12.0));
    let share = math::min(share, 0.45);
    let partials = partials(kind, string, stroke, fret, share, rate);
    let tuned = stroke.hz * (1.0 - sharpness(&partials, body, stroke.hz));

    let mut random = Random::new(900 + stroke.string as i64);
    let mut swings = Vec::new();
    for Partial {
        n,
        ratio,
        force,
        loss,
    } in partials
    {
        let hz = tuned * ratio;
        let force = force * body.gains_at(hz).1;
        let late = 2.0 * PI * LATE * LATE_AT * math::atan(hz / LATE_AT);
        let turned = math::sin(PI * f64::from(n) * share) < 0.0;
        let phase = if turned { PI - late } else { -late };
        let apart = APART * (0.5 + 0.5 * random.next_double());
        let apart = if random.next_bool() { apart } else { -apart };
        if n <= TWO_UP_TO && hz < TWO_BELOW {
            let along = hz * math::pow(2.0, apart / 1200.0);
            // A quarter of a turn either way: neither adds to the other as
            // they start.
            let across = if random.next_bool() {
                PI / 2.0
            } else {
                -PI / 2.0
            };
            swings.push((
                loss * TOWARDS_LOSS,
                Swing::new(TOWARDS * force, phase, hz, loss * TOWARDS_LOSS, rate),
            ));
            swings.push((
                loss * ALONG_LOSS,
                Swing::new(
                    ALONG * force,
                    phase + across,
                    along,
                    loss * ALONG_LOSS,
                    rate,
                ),
            ));
        } else {
            swings.push((loss, Swing::new(force, phase, hz, loss, rate)));
        }
    }
    swings.sort_by(|a, b| a.0.total_cmp(&b.0));
    swings.into_iter().map(|(_, swing)| swing).collect()
}

/// The partials of `string` stopped at `fret`, plucked at `share` of its
/// length, down to 100 dB below the strongest.
fn partials(
    kind: &Kind,
    string: &GuitarString,
    stroke: &Stroke,
    fret: f64,
    share: f64,
    rate: u32,
) -> Vec<Partial> {
    let b = string.stiffness * math::pow(2.0, math::min(fret, 24.0) / 6.0);
    let tone = touch(kind, stroke.attack).tone;
    let pressed = if stroke.emphasis < 0.0 {
        GENTLE
    } else {
        STRONG
    };
    let below = HIGHEST_PARTIAL * f64::from(rate);
    let mut partials = Vec::new();
    for n in 1..=PARTIALS {
        let whole = f64::from(n);
        let ratio = whole * math::sqrt((1.0 + b * whole * whole) / (1.0 + b));
        let hz = stroke.hz * ratio;
        if n > 1 && hz >= below {
            break;
        }
        let db = db_at(kind.radiation, hz)
            + db_at(tone, hz)
            + db_at(pressed, hz) * stroke.emphasis.abs()
            + db_at(string.tone, hz);
        partials.push(Partial {
            n,
            ratio,
            force: stroke.gain * from_db(db) * spread_shape(whole, share, kind.width) / whole,
            loss: string.loss(hz, fret),
        });
    }
    let strongest = partials.iter().fold(0.0, |m, p| math::max(m, p.force));
    partials.retain(|p| p.n == 1 || p.force > 1e-5 * strongest);
    partials
}

/// By which share of its pitch a string of `partials` at `hz` sounds sharp
/// against its fundamental: where the partials, as strong as they sound over
/// the first 0.8 s, best repeat.
fn sharpness(partials: &[Partial], body: &Body, hz: f64) -> f64 {
    let heard: Vec<(f64, f64, f64)> = partials
        .iter()
        .take(30)
        .map(|p| {
            let level = p.force * body.gains_at(hz * p.ratio).0;
            let fall = 2.0 * 0.8 * p.loss;
            let power = level * level * (1.0 - math::exp(-fall)) / fall;
            let n = f64::from(p.n);
            (n, p.ratio / n - 1.0, power)
        })
        .collect();
    let curve: f64 = heard.iter().map(|&(n, _, power)| power * n * n).sum();
    let mut sharp = 0.0;
    for _ in 0..8 {
        let slope: f64 = heard
            .iter()
            .map(|&(n, off, power)| power * n * math::sin(2.0 * PI * n * (off - sharp)))
            .sum();
        sharp += slope / (2.0 * PI * curve);
    }
    sharp
}

/// The rustle of a fingertip resting on the string for `length` samples:
/// noise from 200 Hz to 1.2 kHz, rising to `level` root mean square and
/// stopping within 1 ms as the string slips off.
fn rustle(length: usize, rate: u32, level: f64, seed: i64) -> Vec<f64> {
    let mut noise = white_noise(length, seed);
    filter_in_place(butterworth(200.0, rate, true), &mut noise);
    for _ in 0..2 {
        filter_in_place(butterworth(1200.0, rate, false), &mut noise);
    }
    let gain = level / rms_of(&noise, length);
    let stop = f64::from(rate) / 1000.0;
    for (i, value) in noise.iter_mut().enumerate() {
        let come = math::pow(i as f64 / length as f64, 2.0);
        *value *= gain * come * math::min(1.0, (length - i) as f64 / stop);
    }
    noise
}

/// The tick of a pick letting go of a string: noise above 2 kHz, over its
/// first 3 ms at `level` root mean square, dying away within 40 ms.
fn tick(rate: u32, level: f64, seed: i64) -> Vec<f64> {
    let samples = |ms: usize| ms * rate as usize / 1000;
    let mut noise = white_noise(samples(40), seed);
    filter_in_place(butterworth(2000.0, rate, true), &mut noise);
    let length = noise.len() as f64;
    for (i, value) in noise.iter_mut().enumerate() {
        *value *= math::pow(1.0 - i as f64 / length, 6.0);
    }
    let gain = level / rms_of(&noise, samples(3));
    noise.iter_mut().for_each(|v| *v *= gain);
    noise
}
