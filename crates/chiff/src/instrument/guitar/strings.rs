//! Plucked strings on the guitar's body, held and let go.

use core::f64::consts::{LN_2, PI};

use crate::instrument::GuitarAttack;
use crate::math;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::body::Burst;
use crate::synth::curve::{Curve, curve_at};
use crate::synth::filters::{butterworth, filter_in_place};
use crate::synth::let_go::{INAUDIBLE, Ringing, Start, Swing, damping};
use crate::synth::modal_string::{HIGHEST_PARTIAL, sharpness_of, spread_shape};
use crate::synth::{TAPS, attack_point, double_rate, render_rate, rise, white_noise};
use crate::time::{Micros, samples_for};

use super::body::Body;
use super::kinds::{GuitarString, Kind, Response, db_at};
use super::palm::PalmMute;

/// One string plucked.
pub(super) struct Stroke {
    /// Its place in [`Kind::strings`].
    pub(super) string: usize,
    pub(super) hz: f64,
    /// Its note on the guitar's strings.
    pub(super) key: f64,
    pub(super) start: Micros,
    pub(super) attack: GuitarAttack,
    /// Whether the hand passes on to other strings.
    pub(super) strummed: bool,
    /// The palm on it as it is plucked and while it sounds.
    pub(super) palm: PalmMute,
    pub(super) emphasis: f64,
    pub(super) gain: f64,
    /// Where it is plucked, against [`Kind::reach`].
    pub(super) place: f64,
}

/// How an emphasis of 1 and of −1 change the partials' starting levels, in
/// dB over Hz: from the median to the farther notes of the steel-string
/// guitar's loud and soft layers against its middle one, string by string
/// and fret by fret (Meta), the archtop's (Shinyguitar) near them.
pub(super) const STRONG: &Response = &[
    (300.0, 0.0),
    (600.0, 4.5),
    (1000.0, 7.0),
    (1600.0, 8.5),
    (2500.0, 10.5),
    (4000.0, 13.0),
    (6500.0, 16.0),
];
pub(super) const GENTLE: &Response = &[
    (300.0, 0.0),
    (600.0, -11.0),
    (1000.0, -16.5),
    (1600.0, -19.0),
    (2500.0, -20.0),
    (6500.0, -20.0),
];

/// How far the rustle of a finger lies below the string's force in dB, and
/// how much less at an emphasis of 1 and more at −1: it stays as far below
/// the string's high partials.
const RUSTLE: f64 = 42.0;
const NOISIER: (f64, f64) = (6.0, 16.0);

/// By how many octaves the string slips off more slowly at an emphasis of −1.
const SLOWER: f64 = 2.0;

/// The body takes some 10 ms to sound in full: the share of each partial
/// missing as it starts, over Hz, and how fast that dies away, per s. In
/// Meta's recordings, steel and nylon, picked and with a finger, the bands up
/// to 3 kHz start 6 to 8 dB below what they reach, those above 1 to 3 dB.
const MISSING: &Response = &[(1500.0, 0.6), (6000.0, 0.3)];
const BUILD_UP: f64 = 250.0;

/// The high partials start brighter than they go on: how much louder each
/// starts, in dB over Hz, and how much faster than the rest of it this early
/// part falls, per s; from the same recordings.
const EARLY: &Response = &[
    (1500.0, 0.0),
    (3000.0, 2.0),
    (5600.0, 5.0),
    (11_000.0, 12.0),
];
const EARLY_LOSS: f64 = 40.0;

/// From these Hz on, by an octave higher in full, the partials start out of
/// step: in step, as they leave the pick, they click once a period more
/// sharply than recorded.
const SCATTERED: f64 = 1000.0;
const SCATTER: f64 = 0.6;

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

/// The hand on the strings as it damps them, 42 dB below the note's first
/// 0.3 s, after a gentle pluck softer still by up to [`HAND_SOFTER`] dB,
/// landing over [`HAND_LANDS`] and heard through the body. The damped string
/// all but covers it: as loud as recorded (Shinyguitar), this noise sounds
/// like percussion, not like damping.
const HAND: Burst = Burst {
    lowest: 200.0,
    highest: 1_100.0,
    fade: Micros(30_000),
};
const HAND_LEVEL: f64 = 42.0;
const HAND_SOFTER: f64 = 8.0;
const HAND_LANDS: Micros = Micros(12_000);
const HAND_SEED: u64 = 0x6861_6e64;

/// How long a string sounding on passes from one pitch to the next, a
/// finger landing on it or leaving it.
const PASSES: Micros = Micros(3_000);

/// [`PASSES`] in samples.
pub(super) fn slurs_over(rate: u32) -> usize {
    samples_for(PASSES, rate) as usize
}

/// Strings of a guitar, plucked, the lowest first.
pub(super) struct Played {
    sample_rate: u32,
    rate: u32,
    body: Body,
    strings: Vec<Plucked>,
}

/// How the string of a note alone swings: what the note's partials are where
/// others of the same pitch meet them.
pub(crate) struct Swinging {
    rate: u32,
    body: Body,
    /// The sample at which it slips off finger or pick.
    start: usize,
    swings: Vec<Swing>,
    /// The Hz of its partials, the lowest first.
    pub(crate) partials: Vec<f64>,
    /// The gain that makes it as loud as any other, nearly.
    evens: f64,
}

/// Partials further apart than this in Hz beat: they do not cancel for long.
pub(crate) const MEET: f64 = 1.0;

impl Swinging {
    /// What sounds at `hz`, at most [`MEET`] from it, `after` s from the start of
    /// the note on: its size and its angle.
    pub(crate) fn at(&self, hz: f64, after: f64) -> (f64, f64) {
        let sample = (after * f64::from(self.rate)).round() as usize;
        let sample = sample.saturating_sub(self.start);
        let near = |swing: &&Swing| (swing.hz(self.rate) - hz).abs() <= MEET;
        let places = self.swings.iter().filter(near).map(|s| s.place(sample));
        let (re, im) = places.fold((0.0, 0.0), |(re, im), (a, b)| (re + a, im + b));
        let heard = self.evens * self.body.gains_at(hz).0;
        (heard * (re * re + im * im).sqrt(), im.atan2(re))
    }

    /// Its lowest partial `after` s from the start of the note on, as the body
    /// radiates it: its Hz, its size and its angle.
    pub(crate) fn pitch_at(&self, after: f64) -> Option<(f64, f64, f64)> {
        let &hz = self.partials.first()?;
        let (size, angle) = self.at(hz, after);
        Some((hz, size, angle + self.body.turns(hz)))
    }

    /// The same string once `slurred`, as loud against others as it was.
    pub(super) fn gone_over(self, slurred: Plucked) -> Swinging {
        Swinging {
            start: slurred.start,
            partials: slurred.held.iter().map(|held| held.hz).collect(),
            swings: slurred.swings,
            ..self
        }
    }
}

/// A string from the sample on at which it slips off the finger or the
/// pick, over `slip` samples, with the noise of either from `noise_at` on.
pub(super) struct Plucked {
    hz: f64,
    emphasis: f64,
    start: usize,
    slip: usize,
    swings: Vec<Swing>,
    /// The partials behind `swings`.
    held: Vec<Held>,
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

    /// How its string swings, the only one.
    pub(super) fn swinging(mut self) -> Option<Swinging> {
        let string = self.strings.pop()?;
        let level = |held: &Held| {
            let (radiated, evened) = self.body.gains_at(held.hz);
            held.parts[0].hypot(held.parts[1]) * radiated * evened
        };
        let power: f64 = string.held.iter().map(|held| level(held).powi(2)).sum();
        Some(Swinging {
            rate: self.rate,
            body: self.body,
            start: string.start,
            swings: string.swings,
            partials: string.held.iter().map(|held| held.hz).collect(),
            evens: 1.0 / power.sqrt(),
        })
    }

    /// The sound for `length`, the strings damped `end` before that, and what
    /// it starts with, none if damped sooner than after 0.3 s.
    pub(super) fn sound(
        &self,
        length: Micros,
        end: Micros,
        seed: u64,
    ) -> (Vec<f64>, Option<Start>) {
        let count = samples_for(length, self.rate) as usize;
        let end = (samples_for(end, self.rate) as usize).min(count / 2);
        let damped = count - end;
        let mut sound = self.ringing(count, damped, count);
        let note = damped.min(self.loud());
        let loud = rms_of(&sound, note);
        self.add_hand(&mut sound[damped..], loud, note, seed);
        let start = (note == self.loud()).then_some(Start { loud, noise: 0.0 });
        (self.at_full_rate(sound), start)
    }

    /// `count` samples at the full rate from sample `at` on, where the
    /// strings are damped, those not plucked by then left silent; `seed`
    /// is the hand's, `start` what the sound held on starts with, found by
    /// rendering that much of it where not known.
    pub(super) fn let_go(
        &self,
        at: usize,
        count: usize,
        seed: u64,
        start: Option<Start>,
    ) -> Vec<f64> {
        let times = self.times();
        // Damped a little after `at`, where the interpolation to the full
        // rate no longer reaches back before it.
        let damped = at.div_ceil(times) + TAPS;
        let until = (at + count).div_ceil(times) + TAPS;
        let from = (at / times).saturating_sub(TAPS + 1);
        let settled = self.settled();
        let (from, mut sound) = if from < settled {
            (0, self.ringing(until, damped, damped))
        } else {
            (from, self.ringing_on(settled, from, until, damped))
        };
        // Another start where some strings are not plucked by then.
        let start = start.filter(|_| self.strings.iter().all(|s| s.start < damped));
        let loud = start.map_or_else(
            || {
                let sound = self.ringing(self.loud(), usize::MAX, damped);
                rms_of(&sound, self.loud())
            },
            |start| start.loud,
        );
        self.add_hand(&mut sound[damped - from..], loud, self.loud(), seed);
        let start = at - times * from;
        self.at_full_rate(sound)[start..start + count].to_vec()
    }

    /// The first sample from which all strings ring freely.
    fn settled(&self) -> usize {
        self.strings.iter().map(Plucked::settles).max().unwrap_or(0)
    }

    /// The samples of a note's first 0.3 s.
    fn loud(&self) -> usize {
        samples_for(Micros(300_000), self.rate) as usize
    }

    /// Adds the hand's noise to `end`, its level that of a hand on a note of
    /// `note` samples as loud as `loud`.
    fn add_hand(&self, end: &mut [f64], loud: f64, note: usize, seed: u64) {
        let Some(string) = self.strings.first() else {
            return;
        };
        let seed = seed ^ HAND_SEED;
        let emphases = self.strings.iter().map(|s| s.emphasis);
        let emphasis = emphases.sum::<f64>() / self.strings.len() as f64;
        let level = HAND_LEVEL + HAND_SOFTER * math::max(-emphasis, 0.0);
        let mut noise = HAND.unlevelled(end.len().max(note), string.hz, seed, self.rate);
        let gain = Burst::gain(&noise[..note.min(noise.len())], loud, self.rate, level);
        noise.truncate(end.len());
        let lands = samples_for(HAND_LANDS, self.rate) as usize;
        for (i, value) in noise.iter_mut().take(lands).enumerate() {
            *value *= rise(i as f64 / lands as f64);
        }
        for (value, noise) in end.iter_mut().zip(self.body.board.radiate(&noise)) {
            *value += gain * noise;
        }
    }

    /// The force on the bridge for `count` samples, damped from sample
    /// `damped` on, of the strings that slip off finger or pick before
    /// sample `until`.
    fn force(&self, count: usize, damped: usize, until: usize) -> Vec<f64> {
        let mut force = vec![0.0; count];
        for string in self.strings.iter().filter(|s| s.start < until) {
            string.pull(&mut force, damped, self.rate);
        }
        force
    }

    /// The sound from sample `from` to `until`, the strings, free since
    /// `settled`, damped from `damped` on: found without rendering up to it.
    fn ringing_on(&self, settled: usize, from: usize, until: usize, damped: usize) -> Vec<f64> {
        let board = &self.body.board;
        let force = self.force(settled, usize::MAX, settled);
        let states = board.drive(&force, &mut vec![0.0; settled]);
        let span = from - settled..until - settled;
        board.radiate_from(&states, &self.free(settled, until), span, damped - settled)
    }

    /// `count` samples of the strings on the body, damped from sample
    /// `damped` on, those that slip off finger or pick before sample `until`.
    fn ringing(&self, count: usize, damped: usize, until: usize) -> Vec<f64> {
        let board = &self.body.board;
        let settled = self.settled();
        if settled > count.min(damped).min(until) {
            return board.radiate(&self.force(count, damped, until));
        }
        let start = self.force(settled, usize::MAX, until);
        board.radiate_ringing(&start, &self.free(settled, until), count, damped.min(count))
    }

    /// The strings that slip off finger or pick before sample `until`,
    /// ringing freely from sample `settled` on, and how each is damped.
    fn free(&self, settled: usize, until: usize) -> Vec<(Ringing, f64)> {
        let strings = self.strings.iter().filter(|s| s.start < until);
        strings.map(|s| s.ringing(settled, self.rate)).collect()
    }
}

impl Plucked {
    pub(super) fn new(kind: &Kind, body: &Body, stroke: &Stroke, seed: u64, rate: u32) -> Plucked {
        let seed = seed_for(seed_of(stroke.hz), seed as i64);
        let (swings, held) = swings(kind, body, stroke, None, seed, rate);
        let force = force_of(&swings);
        let samples = |time: i64| samples_for(Micros(time), rate) as usize;
        let start = samples(stroke.start.0);
        let noisier = if stroke.emphasis < 0.0 {
            NOISIER.1
        } else {
            NOISIER.0
        };
        let level = force * from_db(noisier * stroke.emphasis - RUSTLE);
        let (Micros(rest), slip) = slips(stroke.attack, stroke.strummed, stroke.emphasis);
        let (noise_at, noise) = match stroke.attack {
            GuitarAttack::Pick => (start, Vec::new()),
            GuitarAttack::Finger => (start, rustle(samples(rest), rate, level, seed)),
        };
        Plucked {
            hz: stroke.hz,
            emphasis: stroke.emphasis,
            start: start + samples(rest),
            slip: samples(slip.0),
            swings,
            held,
            force,
            noise_at,
            noise,
        }
    }

    /// The string of `stroke` sounding on at its pitch by `slur`, from
    /// sample 0 on.
    pub(super) fn slurred(
        kind: &Kind,
        body: &Body,
        stroke: &Stroke,
        slur: &Slur,
        seed: u64,
        rate: u32,
    ) -> Plucked {
        let seed = seed_for(seed_of(stroke.hz), seed as i64);
        let (swings, held) = swings(kind, body, stroke, Some(slur), seed, rate);
        Plucked {
            hz: stroke.hz,
            emphasis: stroke.emphasis,
            start: 0,
            slip: slurs_over(rate),
            force: force_of(&swings),
            swings,
            held,
            noise_at: 0,
            noise: Vec::new(),
        }
    }

    /// The sample at which it slips off the finger or the pick.
    pub(super) fn starts(&self) -> usize {
        self.start
    }

    pub(super) fn held(&self) -> &[Held] {
        &self.held
    }

    /// The first sample from which on it rings freely.
    pub(super) fn settles(&self) -> usize {
        (self.start + self.slip).max(self.noise_at + self.noise.len())
    }

    /// It ringing freely from sample `settled` on, and how it is damped.
    pub(super) fn ringing(&self, settled: usize, rate: u32) -> (Ringing, f64) {
        let later = |s: &Swing| s.later(settled - self.start);
        let swings = self.swings.iter().map(later).collect();
        let ringing = Ringing::free(swings, INAUDIBLE * self.force);
        (ringing, self.damping(rate))
    }

    /// Adds its force to `bridge`, passing on to another pitch at sample
    /// `passes`.
    pub(super) fn pull_until(&self, bridge: &mut [f64], passes: usize, rate: u32) {
        let over = slurs_over(rate);
        let mut force = vec![0.0; bridge.len().min(passes + over)];
        self.pull(&mut force, usize::MAX, rate);
        if let Some(passing) = force.get_mut(passes..) {
            Plucked::pass(passing, over);
        }
        for (value, force) in bridge.iter_mut().zip(force) {
            *value += force;
        }
    }

    /// Lets `force` go `over` samples long, as its string passes on to another pitch.
    pub(super) fn pass(force: &mut [f64], over: usize) {
        for (i, value) in force.iter_mut().enumerate() {
            *value *= 1.0 - rise(i as f64 / over as f64);
        }
    }

    fn damping(&self, rate: u32) -> f64 {
        damping(curve_at(DAMPED, self.hz), rate)
    }

    /// Adds its force to `bridge`, damped from sample `damped` on.
    pub(super) fn pull(&self, bridge: &mut [f64], damped: usize, rate: u32) {
        for (value, noise) in bridge.iter_mut().skip(self.noise_at).zip(&self.noise) {
            *value += noise;
        }
        let Some(bridge) = bridge.get_mut(self.start..) else {
            return;
        };
        let mut force = vec![0.0; bridge.len()];
        let damped = damped.saturating_sub(self.start);
        let inaudible = INAUDIBLE * self.force;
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

/// How long finger or pick rests on a string or pushes it aside, and how long
/// the string takes to slip off it, slower where plucked gently.
fn slips(attack: GuitarAttack, strummed: bool, emphasis: f64) -> (Micros, Micros) {
    let (rest, slip) = match (attack, strummed) {
        (GuitarAttack::Pick, false) => (2000, 300),
        (GuitarAttack::Pick, true) => (0, 300),
        (GuitarAttack::Finger, false) => (8000, 1500),
        (GuitarAttack::Finger, true) => (6000, 2000),
    };
    let slower = 2f64.powf(SLOWER * math::max(-emphasis, 0.0));
    (Micros(rest), Micros((slip as f64 * slower).round() as i64))
}

/// When a string plucked so is heard to start: as it slips off.
pub(super) fn attack_point(attack: GuitarAttack, strummed: bool, emphasis: f64) -> Micros {
    let (rest, slip) = slips(attack, strummed, emphasis);
    Micros(rest.0 + attack_point::of_rise(slip).0)
}

fn touch(kind: &Kind, attack: GuitarAttack) -> super::kinds::Touch {
    match attack {
        GuitarAttack::Finger => kind.finger,
        GuitarAttack::Pick => kind.pick,
    }
}

fn force_of(swings: &[Swing]) -> f64 {
    (swings.iter().map(|s| s.size() * s.size()).sum::<f64>() / 2.0).sqrt()
}

/// A partial of a string: its number, its frequency against the string's
/// pitch, and its force as it starts.
struct Partial {
    n: u32,
    ratio: f64,
    force: f64,
    loss: f64,
    /// What sounds on from the pitch before, slurred.
    carried: Option<Carried>,
}

/// The force of a partial's two parts, and the phase of the first.
struct Carried {
    towards: f64,
    along: f64,
    phase: f64,
}

/// A partial as its note starts, before the body evens it.
pub(super) struct Held {
    n: u32,
    pub(super) hz: f64,
    /// Its force towards the body and along it.
    pub(super) parts: [f64; 2],
    phase: f64,
    /// Of each part, per s.
    pub(super) losses: [f64; 2],
}

/// How a finger of the left hand changes the pitch of a string: what sounds
/// on of its partials, and what the finger adds as a pluck of the new pitch
/// would, in dB over Hz.
pub(super) struct Finger {
    pub(super) carried: &'static Response,
    pub(super) fresh: &'static Response,
    /// How much more it adds per semitone past the first, up to
    /// [`WIDEST`], in dB.
    pub(super) wider: f64,
}

/// The widest interval in semitones that recordings show.
const WIDEST: f64 = 3.0;

/// A pitch slurred to on a string sounding `held` since `after` s.
pub(super) struct Slur<'a> {
    pub(super) finger: &'a Finger,
    pub(super) held: &'a [Held],
    pub(super) after: f64,
    pub(super) semitones: f64,
    /// How much louder the new pitch is plucked than the one before, which
    /// evens what the body makes of the two.
    pub(super) gain: f64,
}

impl Slur<'_> {
    /// `partial` of the new pitch, at `hz`, plucked, as slurred to.
    fn on(&self, partial: Partial, hz: f64) -> Partial {
        let wider = self.finger.wider * (self.semitones.clamp(1.0, WIDEST) - 1.0);
        let carried = self.gain * from_db(db_at(self.finger.carried, hz));
        let [towards, along] = self.parts_at(hz).map(|part| carried * part);
        let before = self.held.iter().find(|held| held.n == partial.n);
        let phase = before.map_or(0.0, |held| held.phase + 2.0 * PI * held.hz * self.after);
        Partial {
            force: partial.force * from_db(db_at(self.finger.fresh, hz) + wider),
            carried: Some(Carried {
                towards,
                along,
                phase,
            }),
            ..partial
        }
    }

    /// What is left at `hz` of the partials around it, between them in
    /// proportion, or straight where one of them lacks a part.
    fn parts_at(&self, hz: f64) -> [f64; 2] {
        let last = self.held.len() - 1;
        let next = self.held.partition_point(|held| held.hz < hz);
        let (a, b) = (
            &self.held[next.saturating_sub(1)],
            &self.held[next.min(last)],
        );
        let t = if a.hz < b.hz {
            (hz / a.hz).ln() / (b.hz / a.hz).ln()
        } else {
            0.0
        };
        [0, 1].map(|part| {
            let left = |held: &Held| held.parts[part] * (-held.losses[part] * self.after).exp();
            let (a, b) = (left(a), left(b));
            if a > 0.0 && b > 0.0 {
                a * (b / a).powf(t)
            } else {
                a + (b - a) * t
            }
        })
    }
}

/// The string's partials as they swing once it is let go or slurred to its
/// pitch, those that lose their force the slowest first, and the partials
/// from the lowest up.
fn swings(
    kind: &Kind,
    body: &Body,
    stroke: &Stroke,
    slur: Option<&Slur>,
    seed: i64,
    rate: u32,
) -> (Vec<Swing>, Vec<Held>) {
    let string = &kind.strings[stroke.string];
    let fret = math::max(0.0, stroke.key - string.open);
    let share = kind.reach * stroke.place / (0.65 * 2f64.powf(-fret / 12.0));
    let share = math::min(share, 0.45);
    let mut partials = partials(kind, string, stroke, fret, share, rate);
    if let Some(slur) = slur {
        let on = |p: Partial| {
            let hz = stroke.hz * p.ratio;
            slur.on(p, hz)
        };
        partials = partials.into_iter().map(on).collect();
    }
    let heard: Vec<(f64, f64, f64)> = partials
        .iter()
        .take(30)
        .map(|p| {
            let level = p.whole() * body.gains_at(stroke.hz * p.ratio).0;
            let fall = 2.0 * 0.8 * p.loss;
            let power = level * level * (1.0 - (-fall).exp()) / fall;
            let n = f64::from(p.n);
            (n, p.ratio / n - 1.0, power)
        })
        .collect();
    let tuned = stroke.hz * (1.0 - sharpness_of(&heard));

    let mut random = Random::new(900 + stroke.string as i64);
    let mut hand = Random::new(seed);
    let mut swings = Vec::new();
    let mut held = Vec::new();
    for Partial {
        n,
        ratio,
        force: own,
        loss,
        carried,
    } in partials
    {
        let hz = tuned * ratio;
        let evened = body.gains_at(hz).1;
        let force = own * evened;
        let missing = db_at(MISSING, hz);
        let mut add = |force: f64, phase: f64, hz: f64, loss: f64| {
            swings.push((loss, Swing::new(force, phase, hz, loss, rate)));
            let loss = loss + BUILD_UP;
            swings.push((loss, Swing::new(-missing * force, phase, hz, loss, rate)));
        };
        let late = 2.0 * PI * LATE * LATE_AT * (hz / LATE_AT).atan();
        let turned = (PI * f64::from(n) * share).sin() < 0.0;
        let phase = if turned { PI - late } else { -late };
        let scattered = ((hz / SCATTERED).ln() / LN_2).clamp(0.0, 1.0);
        let phase = phase + SCATTER * scattered * PI * (2.0 * hand.next_double() - 1.0);
        // A quarter of a turn from what sounds on: their powers add up.
        let phase = carried.as_ref().map_or(phase, |c| c.phase + PI / 2.0);
        let early = from_db(db_at(EARLY, hz));
        if early > 1.0 {
            let early = force * (early * early - 1.0).sqrt();
            let across = phase + PI * (hand.next_double() - 0.5);
            let loss = loss + EARLY_LOSS;
            add(early, across, hz, loss);
        }
        let apart = APART * (0.5 + 0.5 * random.next_double());
        let apart = if random.next_bool() { apart } else { -apart };
        let two = n <= TWO_UP_TO && hz < TWO_BELOW;
        let (parts, losses) = if two {
            ([TOWARDS, ALONG], [loss * TOWARDS_LOSS, loss * ALONG_LOSS])
        } else {
            ([1.0, 0.0], [loss, loss])
        };
        let mut sounding = Held {
            n,
            hz,
            parts: parts.map(|part| part * own),
            phase,
            losses,
        };
        if two {
            let along = hz * 2f64.powf(apart / 1200.0);
            // A quarter of a turn either way: neither adds to the other as
            // they start.
            let across = if random.next_bool() {
                PI / 2.0
            } else {
                -PI / 2.0
            };
            add(TOWARDS * force, phase, hz, loss * TOWARDS_LOSS);
            add(ALONG * force, phase + across, along, loss * ALONG_LOSS);
            if let Some(c) = &carried {
                let part = Swing::new(c.along * evened, c.phase + across, along, losses[1], rate);
                swings.push((losses[1], part));
                sounding.parts[1] = sounding.parts[1].hypot(c.along);
            }
        } else {
            add(force, phase, hz, loss);
        }
        if let Some(c) = carried {
            let towards = if two {
                c.towards
            } else {
                c.towards.hypot(c.along)
            };
            let part = Swing::new(towards * evened, c.phase, hz, losses[0], rate);
            swings.push((losses[0], part));
            sounding.phase = c.phase + sounding.parts[0].atan2(towards);
            sounding.parts[0] = sounding.parts[0].hypot(towards);
        }
        held.push(sounding);
    }
    swings.sort_by(|a, b| a.0.total_cmp(&b.0));
    (swings.into_iter().map(|(_, swing)| swing).collect(), held)
}

impl Partial {
    /// Its force with what sounds on.
    fn whole(&self) -> f64 {
        let Some(Carried { towards, along, .. }) = self.carried else {
            return self.force;
        };
        (self.force * self.force + towards * towards + along * along).sqrt()
    }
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
    let b = string.stiffness * 2f64.powf(math::min(fret, 24.0) / 6.0);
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
        let ratio = whole * ((1.0 + b * whole * whole) / (1.0 + b)).sqrt();
        let hz = stroke.hz * ratio;
        if n > 1 && hz >= below {
            break;
        }
        let (muted, duller) = stroke.palm.on(hz);
        let db = db_at(kind.radiation, hz)
            + db_at(tone, hz)
            + db_at(pressed, hz) * stroke.emphasis.abs()
            + db_at(string.tone, hz)
            + duller;
        partials.push(Partial {
            n,
            ratio,
            force: stroke.gain * from_db(db) * spread_shape(whole, share, kind.width) / whole,
            loss: string.loss(hz, fret) + muted,
            carried: None,
        });
    }
    let strongest = partials.iter().fold(0.0, |m, p| math::max(m, p.force));
    partials.retain(|p| p.n == 1 || p.force > 1e-5 * strongest);
    partials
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
        let come = (i as f64 / length as f64).powf(2.0);
        *value *= gain * come * math::min(1.0, (length - i) as f64 / stop);
    }
    noise
}
