//! A note's strings on the soundboard: struck, ringing with the pedal up or
//! down, and damped.

use core::f64::consts::PI;

use crate::instrument::PianoPedal;
use crate::math::{self, note_of};
use crate::pitch::{Key, KeyTuning, hz_of};
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::body::{Burst, Soundboard};
use crate::synth::curve::{Curve, curve_at};
use crate::synth::let_go::{INAUDIBLE as LOST, Ringing, Start, Swing, damping, size_of};
use crate::synth::modal_string::{HIGHEST_PARTIAL, sharpness_of, spread_shape};
use crate::synth::{TAPS, attack_point, double_rate, render_rate, rise};
use crate::time::{Micros, samples_for};

use super::body::{diffuse, gain_at, hit, hit_samples, soundboard, swell};
use super::kinds::Kind;
use super::tables::at;

/// The most partials a string has.
const PARTIALS: u32 = 120;

/// Partials this far below the strongest, in dB, are left out.
const INAUDIBLE: f64 = 90.0;

/// Where the hammer strikes, as a share of the string: the recorded bass
/// lacks its 8th, 17th and 25th partial. The gap is not complete, as if the
/// hammer struck over [`WIDTH`] of that either way; towards the treble the
/// levels hold it already.
pub(super) const STRIKE: f64 = 0.119;
const WIDTH: f64 = 0.1;

/// Seconds in which the damped strings fall by 1/e: the medians by region
/// of the keyboard over the Steinway B and the Kawai grand of VCSL
/// (Versilian Studios, CC0), each partial's fall from 3 to 13 dB below its
/// peak; alike from the first partials to those at 7 kHz. Measured again in
/// `tuning/piano`.
const DAMPED: &Curve = &[
    (24, 0.07),
    (36, 0.062),
    (48, 0.042),
    (60, 0.032),
    (72, 0.026),
    (84, 0.018),
];

/// How strings fall with the pedal halfway, by key: most of their swing quickly, by
/// `fast` per s on top of their own losses, and the share `rest` of it slowly, by
/// `slow`. Fitted to a Yamaha grand; see `tuning/piano-pedal`.
pub(super) struct Brushed {
    pub(super) fast: &'static Curve,
    pub(super) slow: &'static Curve,
    pub(super) rest: &'static Curve,
}

pub(super) const HALFWAY: Brushed = Brushed {
    fast: &[(32, 1.3), (44, 6.6), (56, 9.1), (68, 7.5), (80, 8.5)],
    slow: &[(32, 0.32), (44, 1.64), (56, 2.39), (68, 1.88), (80, 2.14)],
    rest: &[(32, 0.19), (44, 0.83), (56, 0.46), (68, 0.26), (80, 0.34)],
};

/// The highest key with a damper, D♯6: the highest let go in the
/// recordings of both grands is D6 and D♯6, the next ones recorded, E6 and
/// F♯6, have no release. Above it the strings ring on.
const LAST_DAMPER: f64 = 87.0;

/// The action falling back and the damper landing, as two bands of noise and
/// each one's level in dB below the note's first 0.3 s, over its first
/// 30 ms: so that the noise between the partials of a release lies in each
/// octave from 60 Hz to 4 kHz within 5 dB of the medians over both grands
/// and the Knight upright of VCSL from C4 up. In the tenor theirs is up to
/// 12 dB quieter above 500 Hz; above 4 kHz they are louder, some 80 dB below
/// the note.
const ACTION: [(Burst, f64); 2] = [
    (
        Burst {
            lowest: 60.0,
            highest: 500.0,
            fade: Micros(80_000),
        },
        36.0,
    ),
    (
        Burst {
            lowest: 500.0,
            highest: 2000.0,
            fade: Micros(60_000),
        },
        46.0,
    ),
];

/// Sets the noise of the action apart from the knock of the note's start.
const ACTION_SEED: u64 = 0x6461_6d70;

/// The shortest a release is, for the noise of the action to fade.
const SHORTEST: Micros = Micros(300_000);

/// How many times [`DAMPED`] a release lasts: the strings fall by 50 dB.
const FALLS: f64 = 5.8;

/// How long strings without a damper ring on at most.
const UNDAMPED: Micros = Micros(2_000_000);

/// How long before the key is let go the synthesis starts: longer than
/// the swell, and than the all-passes take to forget that it starts there.
const BEFORE: Micros = Micros(150_000);

/// How long the hammer stays on the string, in ms.
const CONTACT: &Curve = &[(24, 4.0), (48, 3.0), (72, 1.5), (96, 0.6)];

/// How much of the faster part the second string of a unison holds, and how
/// far it and the slower part lie off the first, in cents and by their
/// inharmonicity: the recorded partials beat by 1 to 3 dB. The notes up to
/// A1 have a single string.
const SECOND: f64 = 0.28;
const SECOND_OFF: (f64, f64) = (1.2, 1.04);
const SLOWER_OFF: (f64, f64) = (-0.9, 0.98);

/// With the pedal down the first partials lose their force more slowly, as
/// the strings tuned to them give some back: their losses against those with
/// it up, by the number of the partial (Steinway B, VCSL).
const EASED: [f64; 5] = [0.55, 0.62, 0.75, 0.85, 0.93];

/// The other strings with the pedal down, one to a key in this range: each
/// sounds at its pitch, [`HALO`] dB below the struck string's partials there,
/// closer by [`KIN`] dB where it shares one of its first partials, and rises
/// over [`HALO_RISE`].
const HALO_KEYS: core::ops::RangeInclusive<u8> = 28..=100;
const HALO: &[(f64, f64)] = &[
    (27.0, 25.0),
    (40.0, 31.0),
    (52.0, 33.0),
    (64.0, 45.0),
    (76.0, 51.0),
    (90.0, 55.0),
];
const KIN: f64 = 8.0;
const HALO_RISE: Micros = Micros(60_000);

/// Whether the strings of the note at `hz` have a damper.
pub(super) fn has_damper(hz: f64) -> bool {
    note_of(hz) < LAST_DAMPER + 0.5
}

/// The parts of a string's swing at `hz` with the dampers on it, those of `pedal`:
/// the share of each, and by how much faster it falls, per s.
///
/// Measured halfway; on either side a guess. Towards a quarter the falls grow by
/// their ratio to those of the whole damper, towards three quarters they shrink
/// evenly to none.
fn dampers(hz: f64, pedal: PianoPedal) -> [(f64, f64); 2] {
    if !has_damper(hz) {
        return [(1.0, 0.0), (0.0, 0.0)];
    }
    let whole = 1.0 / curve_at(DAMPED, hz);
    if !pedal.is_between() {
        return [(1.0, whole), (0.0, whole)];
    }
    let halfway = (f64::from(pedal.depth()) - 50.0) / 25.0;
    let falls = |curve| {
        let fall = curve_at(curve, hz);
        if halfway < 0.0 {
            fall * (whole / fall).powf(-halfway)
        } else {
            fall * (1.0 - halfway)
        }
    };
    let rest = curve_at(HALFWAY.rest, hz);
    [
        (1.0 - rest, falls(HALFWAY.fast)),
        (rest, falls(HALFWAY.slow)),
    ]
}

/// How long the release of the note at `hz` sounds: 300 ms, in the bass up
/// to 406 ms; without a damper 2 s, and up to that with the pedal partly down.
pub(crate) fn release_length(hz: f64, pedal: PianoPedal) -> Micros {
    if !has_damper(hz) {
        return UNDAMPED;
    }
    if pedal.is_between() {
        let [_, (rest, slow)] = dampers(hz, pedal);
        let falls = Micros(((FALLS + rest.ln()) / slow * 1e6).round() as i64);
        return falls.clamp(SHORTEST, UNDAMPED);
    }
    let falls = Micros((FALLS * curve_at(DAMPED, hz) * 1e6).round() as i64);
    falls.max(SHORTEST)
}

/// How long the end of a release fades out.
pub(super) fn release_fade(hz: f64, pedal: PianoPedal) -> Micros {
    if pedal.is_between() {
        Micros(release_length(hz, pedal).0 / 2)
    } else if has_damper(hz) {
        Micros(100_000)
    } else {
        Micros(1_000_000)
    }
}

/// Strings ringing since sample 0, rising over `rise` samples; damped, they
/// fall by the factor `damping` per sample faster.
struct Strings {
    swings: Vec<Swing>,
    rise: usize,
    damping: f64,
}

/// A note's strings, struck at sample 0, on the soundboard.
pub(super) struct Struck<'a> {
    kind: &'a Kind<'a>,
    hz: f64,
    emphasis: f64,
    seed: u64,
    sample_rate: u32,
    rate: u32,
    board: Soundboard,
    strings: Vec<Strings>,
}

impl<'a> Struck<'a> {
    pub(super) fn new(
        kind: &'a Kind<'a>,
        hz: f64,
        emphasis: f64,
        pedal: PianoPedal,
        strung: Option<&KeyTuning>,
        seed: u64,
        sample_rate: u32,
    ) -> Struck<'a> {
        let rate = render_rate(sample_rate);
        let board = soundboard(rate);
        let contact = contact(hz, emphasis);
        let rise = (contact * f64::from(rate) / 1000.0) as usize + 1;
        let swings = struck_swings(kind, hz, emphasis, pedal.is_down(), &board, rate);
        let mut strings = if pedal.is_between() {
            let part = |(share, fall): (f64, f64)| Strings {
                swings: swings.iter().map(|swing| swing.scaled(share)).collect(),
                rise,
                damping: damping(1.0 / fall, rate),
            };
            dampers(hz, pedal).map(part).into()
        } else {
            vec![Strings {
                swings,
                rise,
                damping: damping_at(hz, rate),
            }]
        };
        if pedal.is_down() || pedal.is_between() {
            strings.extend(halo(kind, hz, emphasis, pedal, strung, &board, rate));
        }
        Struck {
            kind,
            hz,
            emphasis,
            seed,
            sample_rate,
            rate,
            board,
            strings,
        }
    }

    /// When the note is heard to start: as its tone swells.
    pub(super) fn attack_point(kind: &Kind, hz: f64, emphasis: f64) -> Micros {
        let contact = contact(hz, emphasis);
        let gain = |seconds| gain_at(seconds, hz, emphasis, kind.at_once, contact);
        attack_point::of_gain(gain, Micros(100_000))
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

    /// The note for `length`, its dampers falling `end` before that, and what
    /// it starts with.
    pub(super) fn sound(&self, length: Micros, end: Micros) -> (Vec<f64>, Start) {
        let count = samples_for(length, self.rate) as usize;
        let end = (samples_for(end, self.rate) as usize).min(count / 2);
        let damped = count - end;
        let (mut sound, start) = self.held(count, damped);
        if has_damper(self.hz) {
            let note = damped.min(self.loud());
            let loud = rms_of(&sound, note);
            self.add_action(&mut sound[damped..], loud, note);
        }
        self.add_knock(&mut sound, 0, &start);
        (self.at_full_rate(sound), start)
    }

    /// `count` samples at the full rate from sample `at` on, where the
    /// dampers fall; `start` is what the note starts with, found by rendering
    /// that much of it where not known.
    pub(super) fn let_go(&self, at: usize, count: usize, start: Option<Start>) -> Vec<f64> {
        let times = self.times();
        // Damped a little after `at`, where the interpolation to the full
        // rate no longer reaches back before it.
        let damped = at.div_ceil(times) + TAPS;
        let until = (at + count).div_ceil(times) + TAPS;
        let from = (at / times).saturating_sub(samples_for(BEFORE, self.rate) as usize);
        let settled = self.settled();
        let gains = start.unwrap_or_else(|| self.held(self.loud(), usize::MAX).1);
        let (from, mut sound) = if from < settled {
            (0, self.held(until, damped).0)
        } else {
            let mut sound = self.ringing_on(settled, from, until, damped);
            diffuse(&mut sound, self.hz, self.rate);
            (from, sound)
        };
        if has_damper(self.hz) {
            self.add_action(&mut sound[damped - from..], gains.loud, self.loud());
        }
        self.add_knock(&mut sound, from, &gains);
        let start = at - times * from;
        self.at_full_rate(sound)[start..start + count].to_vec()
    }

    /// The samples of a note's first 0.3 s.
    fn loud(&self) -> usize {
        samples_for(Micros(300_000), self.rate) as usize
    }

    /// `count` samples of the note, damped from sample `damped` on, and what
    /// its knock and its hit are levelled by.
    fn held(&self, count: usize, damped: usize) -> (Vec<f64>, Start) {
        let settled = self.settled();
        let mut sound = if settled > count.min(damped) {
            self.board.radiate(&self.force(count, damped))
        } else {
            let start = self.force(settled, usize::MAX);
            let strings = self.free(settled);
            self.board
                .radiate_ringing(&start, &strings, count, damped.min(count))
        };
        diffuse(&mut sound, self.hz, self.rate);
        swell(
            &mut sound,
            self.hz,
            self.emphasis,
            self.kind.at_once,
            self.rate,
        );
        let level = curve_at(self.kind.knocks, self.hz);
        let (_, noise) = self
            .kind
            .knock
            .noise(&sound, self.hz, self.seed, self.rate, level);
        let loud = rms_of(&sound, self.loud());
        (sound, Start { loud, noise })
    }

    /// Adds the knock, the case and the hit of the note's start to `sound`, which
    /// starts at sample `from`.
    fn add_knock(&self, sound: &mut [f64], from: usize, start: &Start) {
        let knock = &self.kind.knock;
        if from < knock.samples(self.rate) {
            let noise = knock.unlevelled(from + sound.len(), self.hz, self.seed, self.rate);
            for (value, noise) in sound.iter_mut().zip(noise.iter().skip(from)) {
                *value += start.noise * noise;
            }
        }
        if let Some(case) = &self.kind.case {
            let swings = case.struck(self.hz, self.emphasis, self.seed, self.rate);
            let swings: Vec<Swing> = swings.iter().map(|s| s.later(from)).collect();
            let mut case = vec![0.0; sound.len()];
            Swing::add_all(&swings, &mut case, usize::MAX, 1.0, 1e-6);
            for (value, case) in sound.iter_mut().zip(case) {
                *value += start.loud * case;
            }
        }
        if self.emphasis <= 0.0 || from >= hit_samples(self.rate) {
            return;
        }
        let hit = hit(&self.board, contact(self.hz, self.emphasis), self.rate);
        let level = self.emphasis * from_db(-curve_at(self.kind.hits, self.hz));
        let first = samples_for(Micros(30_000), self.rate) as usize;
        let gain = level * start.loud / rms_of(&hit, first);
        for (value, hit) in sound.iter_mut().zip(hit.iter().skip(from)) {
            *value += gain * hit;
        }
    }

    /// Adds the action falling back to `end`, its level against a note of
    /// `note` samples as loud as `loud`.
    fn add_action(&self, end: &mut [f64], loud: f64, note: usize) {
        for (burst, level) in ACTION {
            let seed = self.seed ^ ACTION_SEED ^ burst.lowest.to_bits();
            let noise = burst.unlevelled(end.len().max(note), self.hz, seed, self.rate);
            let heard = &noise[..note.min(noise.len())];
            let gain = Burst::gain(heard, loud, self.rate, level);
            for (value, noise) in end.iter_mut().zip(noise) {
                *value += gain * noise;
            }
        }
    }

    /// The force on the bridge for `count` samples, damped from sample
    /// `damped` on.
    fn force(&self, count: usize, damped: usize) -> Vec<f64> {
        let mut bridge = vec![0.0; count];
        for strings in &self.strings {
            let mut force = vec![0.0; count];
            strings.pull(&mut force, damped);
            for (value, force) in bridge.iter_mut().zip(force) {
                *value += force;
            }
        }
        bridge
    }

    /// The sound from sample `from` to `until`, the strings, free since
    /// `settled`, damped from `damped` on: found without rendering up to it.
    fn ringing_on(&self, settled: usize, from: usize, until: usize, damped: usize) -> Vec<f64> {
        let force = self.force(settled, usize::MAX);
        let states = self.board.drive(&force, &mut vec![0.0; settled]);
        let span = from - settled..until - settled;
        self.board
            .radiate_from(&states, &self.free(settled), span, damped - settled)
    }

    /// The first sample from which all strings ring freely.
    fn settled(&self) -> usize {
        self.strings.iter().map(|s| s.rise).max().unwrap_or(0)
    }

    /// The strings ringing freely from sample `settled` on, and how each is
    /// damped.
    fn free(&self, settled: usize) -> Vec<(Ringing, f64)> {
        let free = self.strings.iter().map(|s| {
            let swings = s.swings.iter().map(|swing| swing.later(settled));
            (Ringing::free(swings.collect(), s.inaudible()), s.damping)
        });
        free.collect()
    }
}

impl Strings {
    fn inaudible(&self) -> f64 {
        LOST * size_of(&self.swings)
    }

    /// Their force on the bridge, damped from sample `damped` on.
    fn pull(&self, force: &mut [f64], damped: usize) {
        Swing::add_all(&self.swings, force, damped, self.damping, self.inaudible());
        for (i, value) in force.iter_mut().take(self.rise).enumerate() {
            *value *= rise(i as f64 / self.rise as f64);
        }
    }
}

/// How long the hammer of the note at `hz` stays on the string, in ms.
fn contact(hz: f64, emphasis: f64) -> f64 {
    curve_at(CONTACT, hz) * 2f64.powf(-emphasis)
}

fn damping_at(hz: f64, rate: u32) -> f64 {
    let seconds = if has_damper(hz) {
        curve_at(DAMPED, hz)
    } else {
        f64::INFINITY
    };
    damping(seconds, rate)
}

/// A partial of the struck string: its number, its frequency against the
/// string's pitch, its level in dB, the losses of its two parts per second
/// and the slower one's share of its power.
struct Partial {
    n: f64,
    ratio: f64,
    level: f64,
    fast: f64,
    slow: f64,
    rest: f64,
}

/// The level in dB partial `n` of `key` starts at, struck at `emphasis`.
fn level(kind: &Kind, key: f64, n: f64, emphasis: f64) -> f64 {
    let (pressed, farther) = if emphasis < 0.0 {
        (kind.gentle, kind.farther)
    } else {
        (kind.strong, kind.harder)
    };
    let held = at(kind.level, key, n.min(64.0));
    math::min(at(kind.level, key, n), held)
        + farther * at(pressed, key, n.min(64.0)) * emphasis.abs()
}

fn stretched(n: f64, b: f64) -> f64 {
    n * ((1.0 + b * n * n) / (1.0 + b)).sqrt()
}

fn partials(kind: &Kind, hz: f64, emphasis: f64, pedal: bool, rate: u32) -> Vec<Partial> {
    let (key, b) = (note_of(hz), kind.stiffness.at(hz));
    // The gaps of the hammer's place tell up to E3 and are gone at E4.
    let gaps = ((64.0 - key) / 12.0).clamp(0.0, 1.0);
    let mut partials = Vec::new();
    for number in 1..=PARTIALS {
        let n = f64::from(number);
        let ratio = stretched(n, b);
        if number > 1 && hz * ratio >= HIGHEST_PARTIAL * f64::from(rate) {
            break;
        }
        let shape = spread_shape(n, STRIKE, WIDTH) * core::f64::consts::SQRT_2;
        let gap = if number < 4 {
            0.0
        } else {
            20.0 * shape.ln() / core::f64::consts::LN_10
        };
        let eased = match EASED.get(number as usize - 1) {
            Some(&eased) if pedal => eased,
            _ => 1.0,
        };
        let held = n.min(64.0);
        partials.push(Partial {
            n,
            ratio,
            level: level(kind, key, n, emphasis) + gaps * gap,
            fast: at(kind.fast, key, held).exp() * eased,
            slow: at(kind.slow, key, held).exp() * eased,
            rest: from_db(2.0 * at(kind.rest, key, held)),
        });
    }
    let strongest = partials
        .iter()
        .fold(f64::NEG_INFINITY, |m, p| math::max(m, p.level));
    partials.retain(|p| p.n == 1.0 || p.level > strongest - INAUDIBLE);
    partials
}

/// The struck note's partials as they swing: each in its fast part, of two
/// strings, and its slower part.
fn struck_swings(
    kind: &Kind,
    hz: f64,
    emphasis: f64,
    pedal: bool,
    board: &Soundboard,
    rate: u32,
) -> Vec<Swing> {
    let partials = partials(kind, hz, emphasis, pedal, rate);
    let heard = partials.iter().take(30).map(|p| {
        let fall = 2.0 * 0.8 * p.fast;
        let power = from_db(2.0 * p.level) * (1.0 - (-fall).exp()) / fall;
        (p.n, p.ratio / p.n - 1.0, power)
    });
    let tuned = hz * (1.0 - sharpness_of(&heard.collect::<Vec<_>>()));
    let b = kind.stiffness.at(hz);
    let second = SECOND * ((note_of(hz) - 33.0) / 5.0).clamp(0.2, 1.0);
    let off = |n: f64, (cents, stiffer): (f64, f64)| {
        tuned * stretched(n, b * stiffer) * 2f64.powf(cents / 1200.0)
    };
    let mut swings = Vec::new();
    for p in &partials {
        let turned = (PI * p.n * STRIKE).sin() < 0.0;
        let phase = if turned == (p.n % 2.0 == 0.0) {
            0.0
        } else {
            PI
        } - PI / 2.0;
        let mut add = |part: f64, phase: f64, at: f64, loss: f64| {
            let force = part * from_db(p.level) / board.gain_at(at).sqrt();
            swings.push((loss, Swing::new(force, phase, at, loss, rate)));
        };
        let fast = (1.0 - p.rest).sqrt();
        add(fast * (1.0 - second), phase, tuned * p.ratio, p.fast);
        add(fast * second, phase, off(p.n, SECOND_OFF), p.fast);
        add(
            p.rest.sqrt(),
            phase + PI / 2.0,
            off(p.n, SLOWER_OFF),
            p.slow,
        );
    }
    slowest_first(swings)
}

/// Those that lose their force the slowest first, so that the others can be
/// left off early.
fn slowest_first(mut swings: Vec<(f64, Swing)>) -> Vec<Swing> {
    swings.sort_by(|a, b| a.0.total_cmp(&b.0));
    swings.into_iter().map(|(_, swing)| swing).collect()
}

/// The key whose damping all strings of the region of `key` share, an octave
/// to a region, the last damper between two.
pub(super) fn region_of(key: f64) -> f64 {
    let middle = (key / 12.0).floor() * 12.0 + 6.0;
    if key > LAST_DAMPER {
        middle.max(LAST_DAMPER + 1.0)
    } else {
        middle.min(LAST_DAMPER)
    }
}

/// What each key's draws for the others start from: of the seeds 1 to 16, the
/// one with which the pedal of the grand, down, adds the most at the keys where
/// it adds least and every note keeps to `chiff-tune verify`.
const HALOS: i64 = 10;

/// The other strings ringing along with the note at `hz`, all undamped by the
/// pedal, or brushed by their dampers from the start where that is partly down, and
/// then not damped any further as the key comes up: by region of the keyboard, as their dampers will fall. They are tuned
/// as `strung`; one tuned off the keys of a piano, or not at all, is silent.
fn halo(
    kind: &Kind,
    hz: f64,
    emphasis: f64,
    pedal: PianoPedal,
    strung: Option<&KeyTuning>,
    board: &Soundboard,
    rate: u32,
) -> Vec<Strings> {
    let compass = f64::from(Key::A0.midi())..=f64::from(Key::C8.midi());
    let key = note_of(hz);
    let below = HALO
        .partition_point(|&(k, _)| k <= key)
        .clamp(1, HALO.len() - 1);
    let ((k0, a), (k1, b)) = (HALO[below - 1], HALO[below]);
    let under = a + (b - a) * ((key - k0) / (k1 - k0)).clamp(0.0, 1.0);
    let mut random = Random::new(seed_for(HALOS, seed_of(hz)));
    let mut regions: Vec<(f64, Vec<(f64, Swing)>)> = Vec::new();
    for other in HALO_KEYS {
        let cents = 6.0 * random.next_double() - 3.0;
        let phase = 2.0 * PI * random.next_double();
        let size = 6.0 * random.next_double() - 3.0;
        let place = strung.map_or(Some(f64::from(other)), |strung| strung.place(other));
        let Some(other) = place.filter(|place| compass.contains(place)) else {
            continue;
        };
        let at_hz = hz_of(other + cents / 100.0);
        let apart = other - key;
        if apart.abs() < 0.5 || at_hz >= HIGHEST_PARTIAL * f64::from(rate) {
            continue;
        }
        let kin = [12.0, 19.0, 24.0, 28.0, 31.0, 34.0, 36.0];
        let kin = kin.iter().any(|&k: &f64| (apart.abs() - k).abs() < 0.5);
        let ratio = at_hz / hz;
        // Below the note only its knock moves them, but for their own
        // partials.
        let near = if ratio < 1.0 {
            level(kind, key, 1.0, emphasis).max(level(kind, key, 2.0, emphasis))
                + 6.0 * apart / 12.0
        } else {
            level(kind, key, ratio, emphasis)
        };
        let db = near - under + size + if kin { KIN } else { 0.0 };
        let loss = 1.5 * at(kind.slow, other, 1.0).exp();
        let force = from_db(db) / board.gain_at(at_hz).sqrt();
        if pedal.is_between() {
            let brushed = dampers(hz_of(other), pedal).map(|(share, fall)| {
                let loss = loss + fall;
                (loss, Swing::new(share * force, phase, at_hz, loss, rate))
            });
            match regions.first_mut() {
                Some((_, swings)) => swings.extend(brushed),
                None => regions.push((1.0, brushed.into())),
            }
            continue;
        }
        let swing = Swing::new(force, phase, at_hz, loss, rate);
        let place = damping_at(hz_of(region_of(other)), rate);
        match regions.last_mut() {
            Some((damping, swings)) if *damping == place => swings.push((loss, swing)),
            _ => regions.push((place, vec![(loss, swing)])),
        }
    }
    let rise = samples_for(HALO_RISE, rate) as usize;
    regions
        .into_iter()
        .map(|(damping, swings)| Strings {
            swings: slowest_first(swings),
            rise,
            damping,
        })
        .collect()
}
