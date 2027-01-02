//! The bow on the string: one period of the string's swing read over and over
//! at the pitch of the moment, its strength and brightness by how firmly the
//! bow holds it, and the hiss of the hair as it slips.

use core::f64::consts::PI;

use super::RELEASE;
use super::phrase::Led;
use super::strings::VOICES;
use super::wood::Wood;
use crate::math::note_of;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::from_db;
use crate::synth::additive::smooth_noise;
use crate::synth::loudness::{NOTE_LOUDNESS, lufs, weight_at};
use crate::synth::run::hold_peak;
use crate::synth::{attack_point, rise};
use crate::time::Micros;

/// A note on the bow, from sample `start`, let go or followed at `end`: on the
/// bow of the note before where `slurred`; else its bow takes `attack` samples
/// to set the string swinging. `joined` where another follows at once.
#[derive(Clone, Copy)]
pub(super) struct Bowed {
    pub(super) hz: f64,
    pub(super) start: usize,
    /// Where its step starts: the bow is there sooner.
    pub(super) written: usize,
    pub(super) end: usize,
    /// Where its step ends: the bow may leave sooner, for the next note.
    pub(super) written_end: usize,
    pub(super) slurred: bool,
    pub(super) attack: usize,
    pub(super) joined: bool,
    /// Whether the bow starts it from rest.
    pub(super) fresh: bool,
    pub(super) seed: i64,
    /// Its string, of [`VOICES`].
    pub(super) string: usize,
    /// Whether no finger is on it.
    pub(super) open: bool,
    /// How loud it is beside a note alone.
    pub(super) share: f64,
    /// Whether another string under the same bow leads it.
    pub(super) under: bool,
}

/// Samples of a stored period.
const PERIOD: usize = 4096;

/// The highest partial the string drives, in Hz.
const HIGHEST: f64 = 13_000.0;

/// How far a vibrato swings either way in cents on the C string and from A4 up,
/// and its rate in Hz; each note draws its own, wider or narrower by up to so
/// many octaves, and faster or slower by up to a share.
pub(super) const VIBRATO: (f64, f64) = (15.0, 22.0);
pub(super) const VIBRATO_RATE: f64 = 5.6;
pub(super) const VIBRATO_OWN: (f64, f64) = (1.0, 0.1);

/// How uneven a vibrato is from swing to swing: its width and its pace, as
/// shares, and how many times a second they change.
pub(super) const VIBRATO_UNEVEN: (f64, f64, f64) = (0.8, 0.3, 4.0);

/// How the bow and the hand tremble, in dB and cents, and how many times a
/// second.
pub(super) const TREMBLES: (f64, f64, f64) = (1.2, 5.0, 26.0);

/// How long after a note's start its vibrato sets in at the latest, and how
/// long it grows, in seconds; and its share where the hand swings on from the
/// note before in a slur.
pub(super) const VIBRATO_AFTER: f64 = 0.10;
pub(super) const VIBRATO_GROWS: f64 = 0.25;
pub(super) const VIBRATO_ON: f64 = 0.55;

/// How the pitch strays in cents: slowly, a few times a second, and from period
/// to period.
pub(super) const STRAY: (f64, f64, f64) = (4.0, 3.0, 1.0);

/// How many cents flat a string starts at most, until it swings as the bow
/// asks, some 40 ms later.
pub(super) const FLAT: f64 = 10.0;

/// How the strength of the bow strays in dB: slowly, a few times a second, and
/// from period to period.
pub(super) const UNEVEN: (f64, f64, f64) = (2.8, 2.8, 0.3);

/// How much the bow strays in a run, where it is led, in dB: slowly, and a few
/// times a second.
pub(super) const LED_STRAYS: f64 = 1.6;

/// The swell of a bow, in dB: how far below its fullest it starts, and how long
/// it takes there, in seconds; how far it falls until it ends; and how far it
/// is eased, over how many seconds, before it turns or leaves.
pub(super) const SWELL: (f64, f64) = (4.0, 0.28);
pub(super) const FALLS: f64 = 3.5;
/// The swell of a bow that starts from rest, which bites at once, and where in
/// it, as a share, it is at its fullest.
pub(super) const BITES: (f64, f64) = (1.0, 0.10);
pub(super) const FULLEST: (f64, f64) = (0.22, 0.45);
pub(super) const EASED: (f64, f64) = (2.5, 0.06);

/// How many dB the upper partials fade as the bow eases, before it turns or
/// leaves; not where it stays on the string.
pub(super) const EASED_DULLS: f64 = 6.0;

/// How many dB a bow is stronger or weaker than another at most.
pub(super) const OWN_LEVEL: f64 = 1.0;

/// How many dB a note's highest partials gain for one of its lowest, as the
/// bow presses.
pub(super) const PRESSED: f64 = 1.3;

/// How long a finger takes to the next note of a slur, in seconds.
pub(super) const FINGER: f64 = 0.028;

/// How long the string swings on where the bow turns.
pub(super) const TURNS: f64 = 0.035;

/// How many times its hiss the hair adds as the bow catches the string, and
/// as it turns or leaves; and how long that takes to fade, in seconds.
pub(super) const CATCH: (f64, f64) = (6.0, 6.0);
pub(super) const CATCHES: f64 = 0.04;

/// How unevenly the string slips as the bow turns, leaves or catches it, which
/// scratches at its own pitch: by how many cents and dB one period differs from
/// the next at most; how long that takes to come and go, in seconds; how long
/// before a bow's end it is strongest; and how many dB the edge of the tone,
/// from `EDGE` on, loses as it does.
pub(super) const SCRATCH: (f64, f64) = (60.0, 1.0);
pub(super) const SCRATCHES: f64 = 0.035;
pub(super) const SCRATCH_BEFORE: f64 = 0.02;
pub(super) const SCRATCH_DULLS: f64 = 12.0;

/// How one change of the bow differs from another: how many times as much it
/// scratches, at the least and the most; how many times longer or shorter, and
/// how many seconds earlier or later, at most; how many times more or less the
/// hair hisses, at most; and by what share more or less the bow is eased.
pub(super) const SCRATCH_OWN: (f64, f64) = (0.4, 2.2);
pub(super) const SCRATCHES_OWN: f64 = 1.7;
pub(super) const SCRATCH_BEFORE_OWN: f64 = 0.02;
pub(super) const CATCH_OWN: f64 = 2.5;
pub(super) const EASED_OWN: f64 = 1.0;

/// In a rest no longer than this, in seconds, the bow does not leave the string:
/// it is set anew, brushing it. How many times its hiss the hair adds as it
/// does; and how many dB the string falls there, over how many seconds, held
/// back by the hair, until it swings anew.
pub(super) const STAYS_ON: f64 = 0.3;
pub(super) const BRUSHES: f64 = 6.0;
pub(super) const HELD_BACK: (f64, f64) = (8.0, 0.06);

/// The share of its hiss, as recorded, that the hair gives.
pub(super) const HISS: f64 = 0.42;

/// Where the edge of the tone begins, in Hz, that flares up and fades by
/// itself: how strong it is in dB beside the recordings that the strings are
/// fitted to, by how many it strays, how much stronger one note's is than
/// another's at most, and how it flares before the bow turns, at most and over
/// how many seconds.
pub(super) const EDGE: f64 = 2_800.0;
pub(super) const EDGE_LEVEL: f64 = 1.0;
pub(super) const EDGE_STRAYS: f64 = 4.0;
pub(super) const EDGE_OWN: f64 = 2.0;
pub(super) const FLARES: (f64, f64) = (1.5, 0.22);

/// From about where on each partial goes its own way, in Hz and at the least by
/// which partial, so that they do not buzz as one; the share of each that stays, and how far the rest strays,
/// so many times a second.
pub(super) const LOOSE: f64 = 1000.0;
pub(super) const LOOSE_FROM: f64 = 4.0;
pub(super) const STAYS: f64 = 0.45;
pub(super) const LOOSENS: (f64, f64) = (1.15, 7.0);

/// The squeak of the string: lines at no multiple of its pitch, in Hz and dB
/// beside the note; how far they waver, as a share; and by how many dB they
/// come and go.
pub(super) const SQUEAK: [(f64, f64); 2] = [(5_700.0, -53.0), (7_400.0, -56.0)];
pub(super) const WAVERS: (f64, f64) = (0.035, 0.02);
pub(super) const COMES: f64 = 12.0;

/// About how strong a note is, which the squeak is set against.
pub(super) const NOTE_STRENGTH: f64 = 0.15;

/// A period of the string: as it swings held firmly by the bow, the edge of
/// that tone, and with only its lower partials, as it starts and as it rings
/// on. The loose ones hold what of the first two comes and goes, partial by
/// partial, each in phases of its own.
struct Period {
    firm: Vec<f64>,
    edge: Vec<f64>,
    loose: [(Vec<f64>, Vec<f64>); 2],
    soft: Vec<f64>,
}

fn period(drive: &[f64], gain: f64, hz: f64, seed: i64) -> Period {
    let sines: Vec<f64> = (0..PERIOD)
        .map(|i| (2.0 * PI * i as f64 / PERIOD as f64).sin())
        .collect();
    // The sum of the partials, each at a level and shifted by a phase.
    let sum = |level: &dyn Fn(usize) -> f64, shifts: &[usize]| {
        let mut wave = vec![0.0; PERIOD + 1];
        for (n, &a) in drive.iter().enumerate() {
            let a = a * gain * level(n + 1);
            if a.abs() < 1e-7 {
                continue;
            }
            for (i, value) in wave.iter_mut().enumerate() {
                *value += a * sines[(i * (n + 1) + shifts[n]) % PERIOD];
            }
        }
        wave
    };
    let edge = |n: usize| 1.0 / (1.0 + (EDGE / (n as f64 * hz)).powi(8));
    let from = LOOSE.max(LOOSE_FROM * hz);
    let loose = |n: usize| 1.0 / (1.0 + (from / (n as f64 * hz)).powi(6));
    let mut drawn = Random::new(seed);
    let mut shifts = |share: &dyn Fn(usize) -> f64| -> Vec<usize> {
        (1..=drive.len())
            .map(|n| (share(n) * drawn.next_double() * PERIOD as f64) as usize)
            .collect()
    };
    let stays = |n: usize| 1.0 - (1.0 - STAYS) * loose(n);
    let own = shifts(&loose);
    Period {
        firm: sum(&|n| (1.0 - edge(n)) * stays(n), &own),
        edge: sum(&|n| edge(n) * stays(n), &own),
        loose: core::array::from_fn(|_| {
            let any = shifts(&|_| 1.0);
            (
                sum(&|n| (1.0 - edge(n)) * loose(n), &any),
                sum(&|n| edge(n) * loose(n), &any),
            )
        }),
        soft: sum(&|n| held_softly(n, hz), &own),
    }
}

/// How strong partial `n` of a note at `hz` is, against its full strength, as
/// the bow only starts to hold the string.
fn held_softly(n: usize, hz: f64) -> f64 {
    1.0 / (1.0 + (n as f64 * hz / 450.0).powi(2))
}

fn read(wave: &[f64], phase: f64) -> f64 {
    let at = phase * PERIOD as f64;
    let i = at as usize;
    wave[i] + (wave[i + 1] - wave[i]) * (at - i as f64)
}

/// The gain that sets a string of `drive` at `hz`, swinging `cents` either way,
/// to note loudness through `wood`.
fn level(drive: &[f64], hz: f64, cents: f64, wood: &Wood, weight: &impl Fn(f64) -> f64) -> f64 {
    let sways = [-0.9, -0.5, 0.0, 0.5, 0.9].map(|at: f64| (at * cents / 1200.0).exp2());
    let mut power = 0.0;
    for (n, a) in drive.iter().enumerate() {
        for sway in sways {
            let at = (n + 1) as f64 * hz * sway;
            power += (a * wood.gain_at(at)).powi(2) * weight(at) / 10.0;
        }
    }
    from_db(NOTE_LOUDNESS - lufs(power))
}

/// Appends the first `count` of `notes`, one after another, `total` samples at
/// `rate`, to `out`, their bows led by `led`, the first going down where `down`.
/// The notes after those are only what the last bow goes on to.
#[allow(clippy::too_many_arguments)]
pub(super) fn play(
    notes: &[Bowed],
    count: usize,
    led: &[Led],
    down: bool,
    total: usize,
    vibrato: f64,
    rate: u32,
    out: &mut Vec<f32>,
) {
    let wood = Wood::new(rate);
    let weight = weight_at(rate);
    let mut force = vec![0.0; total];
    let mut squeak = vec![0.0; total];
    let mut from = 0;
    let mut down = if down { 1.0 } else { -1.0 };
    // Where in its swing the string is as a bow takes it over.
    let mut swung = 0.0;
    while from < count {
        let string = notes[from].string;
        let more = notes[from + 1..]
            .iter()
            .take_while(|n| n.slurred && n.string == string)
            .count();
        let next = notes.get(from + more + 1);
        let bow = &notes[from..=from + more];
        // The bow turning on a string stops its swing; one left for another
        // string rings on.
        let after = match next {
            Some(next) if next.string == string && bow[more].joined => After::Turns,
            Some(next)
                if !bow[more].joined
                    && (next.string == string || stays_on(bow[more].end, next.start, rate)) =>
            {
                After::Until(next.start)
            }
            _ if bow[more].joined && next.is_none_or(|next| next.slurred) => {
                After::Holds(usize::MAX)
            }
            _ => After::Rings(usize::MAX),
        };
        let turns = matches!(after, After::Turns);
        let arm = Arm {
            start: bow[0].start,
            end: bow[more].end,
            first: noted(&bow[0]),
            last: noted(&bow[more]),
            fresh: bow[0].fresh,
            holds: matches!(after, After::Holds(_)),
            led: led.iter().rfind(|led| led.start <= bow[0].start),
        };
        let ended = stroke(
            bow,
            vibrato,
            (down, swung),
            &arm,
            after,
            rate,
            &wood,
            &weight,
            &mut force,
            &mut squeak,
        );
        // The next bow takes the swing over where this one leaves it, half a
        // period on as it goes the other way.
        swung = if turns { (ended + 0.5).fract() } else { 0.0 };
        // The next bow goes the other way, and so does the string.
        if next.is_some_and(|next| !next.slurred) {
            down = -down;
        }
        from += more + 1;
    }
    sound(&wood, &force, &squeak, out);
}

/// Appends what the strings' `force` and `squeak` sound like to `out`.
fn sound(wood: &Wood, force: &[f64], squeak: &[f64], out: &mut Vec<f32>) {
    let sound = wood.radiate(force);
    let start = out.len();
    out.extend(sound.iter().zip(squeak).map(|(&x, &y)| (x + y) as f32));
    hold_peak(&mut out[start..]);
}

/// The bows of a harmony, as [`play`] those of a melody: one bow on up to two
/// strings at once. A string that the bow leaves rings on until it dies away or is
/// bowed again.
#[allow(clippy::too_many_arguments)]
pub(super) fn play_together(
    bows: &[Stroke],
    count: usize,
    led: &[Led],
    down: bool,
    total: usize,
    vibrato: f64,
    rate: u32,
    out: &mut Vec<f32>,
) {
    let wood = Wood::new(rate);
    let weight = weight_at(rate);
    let mut force = vec![0.0; total];
    let mut squeak = vec![0.0; total];
    let mut down = if down { 1.0 } else { -1.0 };
    // Of each string, as in `play`.
    let mut swung = [0.0; VOICES.len()];
    for (k, bow) in bows[..count].iter().enumerate() {
        let next = bows.get(k + 1);
        // Where the string of a part is bowed again.
        let again = |string: usize, part: usize| {
            let here = bow.parts[part + 1..].iter();
            let later = bows[k + 1..].iter().flat_map(|bow| &bow.parts);
            here.chain(later)
                .map(|part| &part[0])
                .find(|note| note.string == string)
                .map_or(usize::MAX, |note| note.start)
        };
        let arm = Arm {
            start: bow.start,
            end: bow.end,
            first: bow.first,
            last: bow.last,
            fresh: bow.fresh,
            holds: false,
            led: led.iter().rfind(|led| led.start <= bow.start),
        };
        let was = core::mem::take(&mut swung);
        for (at, part) in bow.parts.iter().enumerate() {
            let (first, last) = (&part[0], &part[part.len() - 1]);
            let string = first.string;
            let again = again(string, at);
            let after = match next {
                _ if last.end < bow.end => After::Holds(again),
                Some(next) if again == next.start && bow.joined => After::Turns,
                Some(next) if again == next.start => After::Until(next.start),
                Some(next) if !bow.joined && stays_on(bow.end, next.start, rate) => {
                    After::Until(next.start)
                }
                _ => After::Rings(again),
            };
            let turns = matches!(after, After::Turns);
            let from = if first.start == bow.start {
                was[string]
            } else {
                0.0
            };
            let ended = stroke(
                part,
                vibrato,
                (down, from),
                &arm,
                after,
                rate,
                &wood,
                &weight,
                &mut force,
                &mut squeak,
            );
            if turns {
                swung[string] = (ended + 0.5).fract();
            }
        }
        down = -down;
    }
    sound(&wood, &force, &squeak, out);
}

/// A bow of a harmony, from sample `start` to `end`: its `parts`, in the order they
/// start, each the notes that it plays on one string without leaving it.
pub(super) struct Stroke {
    pub(super) start: usize,
    pub(super) end: usize,
    /// Whether it turns into the next.
    pub(super) joined: bool,
    /// Whether it starts from rest.
    pub(super) fresh: bool,
    /// What its first and its last note are drawn from, by [`noted`].
    pub(super) first: i64,
    pub(super) last: i64,
    pub(super) parts: Vec<Vec<Bowed>>,
}

/// How much of a bow's swell and of its scratch and hiss as it catches, turns or
/// leaves a string has that another leads, as shares: the bow leans to the other.
pub(super) const CALM: (f64, f64) = (0.5, 0.5);

/// What is a note's own is drawn from this.
pub(super) fn noted(note: &Bowed) -> i64 {
    seed_for(seed_of(note.hz), note.seed)
}

/// What is drawn from `noted`, from -1 to 1.
fn own_of(noted: i64) -> [f64; 14] {
    let mut drawn = Random::new(seed_for(-48, noted));
    core::array::from_fn(|_| drawn.next_double() * 2.0 - 1.0)
}

/// What the strings under one bow have in common: the arm, from sample `start` to
/// `end`, and the hand that swings on them.
struct Arm<'a> {
    start: usize,
    end: usize,
    first: i64,
    last: i64,
    fresh: bool,
    /// Whether it goes on past its end.
    holds: bool,
    led: Option<&'a Led>,
}

/// What becomes of a string's swing after the last note of a bow on it: it rings
/// on, up to a sample where it is bowed again; or the same as the bow goes on, over
/// to another string or past the end; or up to a sample where the bow is back; or
/// the bow turns on it at once.
enum After {
    Rings(usize),
    Holds(usize),
    Until(usize),
    Turns,
}

/// Whether the bow stays on the string from sample `end` to `next`.
fn stays_on(end: usize, next: usize, rate: u32) -> bool {
    next > end && (next - end) as f64 <= STAYS_ON * f64::from(rate)
}

/// When the string of `note`, a bow from rest, is heard to start at `rate`: as
/// the bow catches it, its upper partials after the lower ones, through the wood.
pub(super) fn attack_point(note: &Bowed, wood: &Wood, rate: u32) -> Micros {
    let seconds_of = |samples: usize| samples as f64 / f64::from(rate);
    let attack = seconds_of(note.attack.max(1));
    let bowed = seconds_of(note.end - note.start);
    let partials: Vec<f64> = VOICES[note.string]
        .drive(note.hz, HIGHEST.min(0.45 * f64::from(rate)))
        .iter()
        .enumerate()
        .map(|(n, a)| a * wood.gain_at((n + 1) as f64 * note.hz))
        .collect();
    let (below, swells) = BITES;
    let swells = swells.min(0.4 * bowed).max(1e-3);
    let below = below * (bowed / 0.35).min(1.0);
    let gain = |n: usize, seconds: f64| {
        let up = |over: f64| rise((seconds / over).min(1.0));
        let soft = held_softly(n + 1, note.hz);
        let tone = soft + (1.0 - soft) * up(1.5 * attack);
        up(attack) * from_db(-below * (1.0 - up(swells))) * tone
    };
    attack_point::of_partials(&partials, gain, Micros(1_000_000))
}

/// How the arm leads a bow of `bowed` seconds, in dB for `count` samples: its
/// swell, by what is its `own`, and how it `strays`, its loudest 400 ms near
/// 0 dB. One `fresh` starts from rest; one `still_held` neither falls nor is
/// eased.
fn arm(
    count: usize,
    bowed: f64,
    (fresh, still_held): (bool, bool),
    (own, eased): ([f64; 14], f64),
    strays: [Vec<f64>; 2],
    led: Option<(&Led, usize)>,
    seconds: f64,
) -> Vec<f64> {
    // In a run, the bow is led; it starts and is eased as any other.
    if let Some((led, start)) = led {
        let eases = EASED.1.min(0.25 * bowed).max(1e-3);
        return (0..count)
            .map(|i| {
                let age = i as f64 * seconds;
                let near = (1.0 - (bowed - age).max(0.0) / eases).clamp(0.0, 1.0);
                let eased = if still_held {
                    0.0
                } else {
                    EASED.0 * (1.0 + EASED_OWN * eased) * rise(near)
                };
                led.at(start + i) - eased + LED_STRAYS * (strays[0][i] + strays[1][i])
            })
            .collect();
    }
    let (below, swells) = if fresh { BITES } else { SWELL };
    let swells = swells.min(0.4 * bowed);
    let eases = EASED.1.min(0.25 * bowed).max(1e-3);
    // A short bow swells less.
    let whole = (bowed / 0.35).min(1.0);
    let peak = bowed * (if fresh { FULLEST.0 } else { FULLEST.1 }) * (1.0 + 0.33 * own[4]);
    let mut arm: Vec<f64> = (0..count)
        .map(|i| {
            let age = i as f64 * seconds;
            let starts = below * whole * (1.0 - rise((age / swells.max(1e-3)).min(1.0)));
            let strays = UNEVEN.0 * strays[0][i] + UNEVEN.1 * strays[1][i];
            if still_held {
                return strays - starts;
            }
            let past = ((age - peak) / (bowed - peak).max(1e-3)).clamp(0.0, 1.0);
            let near = 1.0 - (bowed - age).max(0.0) / eases;
            strays
                - starts
                - FALLS * whole * past * past
                - EASED.0 * (1.0 + EASED_OWN * eased) * rise(near.clamp(0.0, 1.0))
        })
        .collect();
    // Every bow is as loud as another, but for what is its own.
    let every = ((0.01 / seconds) as usize).max(1);
    let powers: Vec<f64> = arm
        .iter()
        .take((bowed / seconds) as usize)
        .step_by(every)
        .map(|db| from_db(*db).powi(2))
        .collect();
    let block = powers.len().clamp(1, 40);
    let loudest = powers
        .windows(block)
        .map(|w| w.iter().sum::<f64>() / block as f64)
        .fold(0.0, f64::max);
    if loudest > 0.0 {
        let own = OWN_LEVEL * own[3] - 10.0 * loudest.log10();
        arm.iter_mut().for_each(|db| *db += own);
    }
    arm
}

/// Adds the notes of one bow on one string to `force`, and what squeaks as it
/// goes, heard as it is, to `squeak`; returns where in its swing, from 0 to 1,
/// the string is as the bow ends.
#[allow(clippy::too_many_arguments)]
fn stroke(
    notes: &[Bowed],
    vibrato: f64,
    (down, swung): (f64, f64),
    bow: &Arm,
    after: After,
    rate: u32,
    wood: &Wood,
    weight: &impl Fn(f64) -> f64,
    force: &mut [f64],
    squeak: &mut [f64],
) -> f64 {
    let seconds = 1.0 / f64::from(rate);
    let (first, last) = (&notes[0], &notes[notes.len() - 1]);
    let start = first.start;
    let end = last.end.min(force.len());
    let string = &VOICES[last.string];
    let near = |next: usize| stays_on(end, next, rate);
    // The last of the release is the wood's alone.
    let ringing = ((RELEASE.0 as f64 / 1e6 - 0.08) / seconds) as usize;
    let (rings, ringing) = match after {
        After::Rings(again) | After::Holds(again) => {
            (string.rings, ringing.min(again.saturating_sub(end)))
        }
        After::Until(next) if near(next) => {
            (string.rings, next - end + (HELD_BACK.1 / seconds) as usize)
        }
        After::Until(next) => (string.rings, ringing.min(next.saturating_sub(end))),
        After::Turns => (TURNS, (5.0 * TURNS / seconds) as usize),
    };
    let stops = force.len().min(end + ringing);
    if stops <= start {
        return 0.0;
    }
    let count = stops - start;
    let highest = HIGHEST.min(0.45 * f64::from(rate));
    // What is each note's own, from -1 to 1.
    let own: Vec<[f64; 14]> = notes.iter().map(|note| own_of(noted(note))).collect();
    let (leads, ends_as) = (own_of(bow.first), own_of(bow.last));
    // One hand swings on all strings under a bow.
    let alone = bow.first == noted(first) && bow.last == noted(last);
    let hand = |k: usize| if alone { own[k] } else { leads };
    let depths: Vec<f64> = notes
        .iter()
        .enumerate()
        .map(|(k, note)| {
            let own = hand(k);
            let stopped = f64::from(!note.open);
            let along = ((note_of(note.hz) - 36.0) / 33.0).clamp(0.0, 1.0);
            vibrato
                * stopped
                * (VIBRATO_OWN.0 * own[0]).exp2()
                * (VIBRATO.0 + (VIBRATO.1 - VIBRATO.0) * along)
        })
        .collect();
    let periods: Vec<Period> = notes
        .iter()
        .zip(&depths)
        .map(|(note, &cents)| {
            let drive = VOICES[note.string].drive(note.hz, highest);
            let gain = note.share * level(&drive, note.hz, cents, wood, weight);
            period(&drive, down * gain, note.hz, seed_for(-55, note.seed))
        })
        .collect();

    let noted = noted(first);
    let stray =
        |salt: i64, per_second: f64| smooth_noise(count, rate, seed_for(salt, noted), per_second);
    // What the arm and the hand do, the same on each string from the bow's start.
    let sooner = start - bow.start;
    let common = |salt: i64, per_second: f64| {
        let seed = seed_for(salt, bow.first);
        let mut values = smooth_noise(sooner + count, rate, seed, per_second);
        values.drain(..sooner);
        values
    };
    let (slow, quick) = (stray(-41, 2.2), stray(-42, 9.0));
    let each = stray(-43, first.hz.min(f64::from(rate) / 4.0));
    let pace = common(-46, VIBRATO_UNEVEN.2);
    let width = common(-59, VIBRATO_UNEVEN.2);
    let (shake, quiver) = (common(-60, TREMBLES.2), common(-61, TREMBLES.2));
    let rough = stray(-49, first.hz.min(f64::from(rate) / 4.0));
    let flares = stray(-51, 1.6);
    let loosens = [-56, -57].map(|salt| stray(salt, LOOSENS.1));
    let (waver, tremble) = (stray(-52, 2.5), stray(-53, 24.0));
    let comes = SQUEAK.map(|(hz, _)| stray(-54 - hz as i64, 5.0));
    let mut lines = [0.0f64; SQUEAK.len()];
    let mut hair = Random::new(seed_for(-47, noted));

    // The strength of the string at the bridge, for the hiss.
    let swing = periods
        .iter()
        .zip(notes)
        .map(|(p, n)| {
            HISS * VOICES[n.string].hiss
                * (p.firm.iter().map(|x| x * x).sum::<f64>() / PERIOD as f64).sqrt()
        })
        .collect::<Vec<_>>();
    let attack = if first.slurred {
        FINGER / seconds
    } else {
        first.attack.max(1) as f64
    };
    let glide = FINGER / seconds;
    let bowed = (end.saturating_sub(start)) as f64 * seconds;
    // How long the bow is set anew on the string, before the next note.
    let set_anew = match after {
        After::Until(next) if near(next) => Some((next - end) as f64 * seconds),
        _ => None,
    };
    let still_held = matches!(after, After::Holds(_));
    let mut arm = arm(
        sooner + count,
        bow.end.min(force.len()).saturating_sub(bow.start) as f64 * seconds,
        (bow.fresh, bow.holds),
        (leads, ends_as[13]),
        [(-44, 1.7), (-45, 8.0)].map(|(salt, per_second)| {
            let seed = seed_for(salt, bow.first);
            smooth_noise(sooner + count, rate, seed, per_second)
        }),
        bow.led.map(|led| (led, bow.start)),
        seconds,
    );
    arm.drain(..sooner);
    let (swells, bites) = if first.under { CALM } else { (1.0, 1.0) };
    if first.under {
        let long = end.saturating_sub(start).clamp(1, count);
        let mean = arm[..long].iter().sum::<f64>() / long as f64;
        for db in &mut arm {
            *db = mean + swells * (*db - mean);
        }
    }
    let (first_own, last_own) = (own[0], own[notes.len() - 1]);
    // What is this change's own: how strong its scratch is, and how long.
    let scratches = |strong: f64, long: f64| {
        let (least, most) = SCRATCH_OWN;
        let strong = bites * least * (most / least).powf(0.5 + 0.5 * strong);
        (strong, SCRATCHES * SCRATCHES_OWN.powf(long))
    };
    let (starts, ends) = (
        scratches(first_own[7], first_own[8]),
        scratches(last_own[9], last_own[10]),
    );
    let ends_before = SCRATCH_BEFORE + SCRATCH_BEFORE_OWN * last_own[11];
    let (hair_starts, hair_ends) = (
        bites * CATCH_OWN.powf(first_own[12]),
        bites * CATCH_OWN.powf(last_own[12]),
    );
    let mut phase = swung;
    let paces = |own: &[f64; 14], uneven: f64| {
        VIBRATO_RATE * (1.0 + VIBRATO_OWN.1 * own[2] + VIBRATO_UNEVEN.1 * uneven) * seconds
    };
    // Where the hand is in its swing as it comes to this string.
    let mut sway = {
        let seed = seed_for(-46, bow.first);
        let before = smooth_noise(sooner, rate, seed, VIBRATO_UNEVEN.2);
        before.iter().fold(0.0, |sway, &x| sway + paces(&leads, x))
    };
    let mut ended = swung;
    let mut now = 0;
    for i in 0..count {
        let at = start + i;
        while now + 1 < notes.len() && at >= notes[now + 1].start {
            now += 1;
        }
        let note = &notes[now];
        let since = (at - note.start) as f64;
        // From the note before to this one.
        let over = if now > 0 {
            rise((since / glide).min(1.0))
        } else {
            1.0
        };
        let before = now.saturating_sub(1);
        let hz = notes[before].hz * (note.hz / notes[before].hz).powf(over);

        let own = &own[now];
        let sets_in = VIBRATO_AFTER * (0.5 + 0.5 * own[1]);
        let grown = rise(((since * seconds - sets_in) / VIBRATO_GROWS).clamp(0.0, 1.0));
        let depth = depths[now]
            * if now > 0 {
                VIBRATO_ON + (1.0 - VIBRATO_ON) * grown
            } else {
                grown
            };
        sway += paces(&hand(now), pace[i]);
        let age = i as f64 * seconds;
        let fresh = if first.slurred {
            0.0
        } else {
            (-age / 0.04).exp()
        };
        // How the string scratches as this bow starts and ends.
        let scratch = if still_held {
            0.0
        } else {
            let from_end = age - (bowed - ends_before);
            ends.0 * (-(from_end / ends.1).powi(2)).exp()
        } + if first.slurred {
            0.0
        } else {
            0.6 * starts.0 * (-(age / starts.1).powi(2)).exp()
        };
        let cents = depth * (1.0 + VIBRATO_UNEVEN.0 * width[i]) * (2.0 * PI * sway).sin()
            + STRAY.0 * slow[i]
            + STRAY.1 * quick[i]
            + TREMBLES.1 * quiver[i]
            + STRAY.2 * (1.0 + 6.0 * fresh) * each[i]
            + SCRATCH.0 * scratch * each[i]
            - FLAT * (0.5 + 0.5 * own[3]) * fresh;
        phase += hz * (cents / 1200.0).exp2() * seconds;
        phase -= phase.floor();
        if at < end {
            ended = phase;
        }

        // The bow catches the string; the string rings on once it has left.
        let caught = rise((i as f64 / attack).min(1.0));
        let firm = rise((i as f64 / (1.5 * attack)).min(1.0));
        let left = at.saturating_sub(end) as f64 * seconds;
        let ending = at.saturating_sub(end) as f64 / ringing.max(1) as f64;
        let arm = arm[i]
            + TREMBLES.0 * shake[i]
            + SCRATCH.1 * scratch * rough[i]
            + UNEVEN.2 * (1.0 + 8.0 * fresh) * rough[i];
        let pressed = from_db(arm);
        let (mut falls, mut dulls) = ((-left / rings).exp(), (-left / (0.4 * rings)).exp());
        let mut fades = rise(1.0 - ending);
        if let Some(rest) = set_anew {
            falls = from_db(-HELD_BACK.0 * rise((left / HELD_BACK.1).min(1.0)));
            dulls = 1.0;
            fades = rise(1.0 - ((left - rest) / HELD_BACK.1).clamp(0.0, 1.0));
        }
        let mut strength = caught * pressed * falls * fades;
        if now > 0 {
            // A finger falling on the string takes some of its swing.
            strength *= 1.0 - 0.3 * (PI * (since / (2.0 * glide)).min(1.0)).sin();
        }
        let eases = if still_held || set_anew.is_some() {
            0.0
        } else {
            rise((1.0 - (bowed - age).max(0.0) / (1.5 * EASED.1)).clamp(0.0, 1.0))
        };
        let firm = firm * from_db((PRESSED - 1.0) * arm - EASED_DULLS * eases) * dulls;
        let nears = 1.0 - ((bowed - age) / FLARES.1).abs().min(1.0);
        let edge = firm
            * from_db(
                EDGE_LEVEL
                    + EDGE_STRAYS * flares[i]
                    + EDGE_OWN * own[5]
                    + FLARES.0 * (0.5 + 0.5 * own[6]) * rise(nears)
                    - SCRATCH_DULLS * scratch,
            );
        let tone = |p: &Period| {
            let soft = read(&p.soft, phase);
            let mut value = soft + (read(&p.firm, phase) - soft) * firm;
            value += read(&p.edge, phase) * edge;
            for ((of_firm, of_edge), loosens) in p.loose.iter().zip(&loosens) {
                let loose = read(of_firm, phase) * firm + read(of_edge, phase) * edge;
                value += LOOSENS.0 * loosens[i] * loose;
            }
            value
        };
        let mut value = tone(&periods[now]);
        if over < 1.0 {
            value = tone(&periods[before]) * (1.0 - over) + value * over;
        }

        let bowing = if at < end { 1.0 } else { (-left / 0.012).exp() };
        // The hair brushes the string until it catches it again.
        let brushes = match set_anew {
            Some(rest) if at >= end && left < rest => {
                hair_ends
                    * (BRUSHES * (left / 0.01).min(1.0) * (1.0 + 0.5 * quick[i])
                        + CATCH.1 * (-left / CATCHES).exp()
                        + CATCH.0 * (-(rest - left).max(0.0) / CATCHES).exp())
            }
            _ => 0.0,
        };
        // The string squeaks while the bow is on it.
        let wavers = 1.0 + WAVERS.0 * waver[i] + WAVERS.1 * tremble[i];
        for (k, &(hz, db)) in SQUEAK.iter().enumerate() {
            lines[k] += hz * wavers * seconds;
            lines[k] -= lines[k].floor();
            if hz < highest {
                let level = note.share * NOTE_STRENGTH * from_db(db + COMES * comes[k][i] + arm);
                squeak[at] += level * caught * bowing * (2.0 * PI * lines[k]).sin();
            }
        }

        // The hair hisses most as the string slips, once a period.
        let slips = (-((phase - 0.5).abs() - 0.5).abs() / 0.12).exp();
        let catches = f64::from(!first.slurred) * hair_starts * CATCH.0 * (-age / CATCHES).exp()
            + hair_ends * CATCH.1 * (-(age - bowed).abs() / CATCHES).exp();
        let presses = (age / 0.008).min(1.0) * bowing;
        let hiss =
            swing[now] * ((pressed + catches) * presses * (0.25 + 2.6 * slips) + 0.8 * brushes);
        force[at] += strength * value + hiss * (hair.next_double() * 2.0 - 1.0);
    }
    ended
}
