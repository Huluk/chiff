//! Runs: notes plucked one after another, or slurred on a string that
//! sounds on, a finger of the left hand hammered onto it or pulled off.

use crate::instrument::{Guitar, GuitarAttack};
use crate::math::{self, note_of};
use crate::sound::{Join, Step};
use crate::synth::loudness::weight_at;
use crate::synth::{double_rate, render_rate};
use crate::time::{Micros, samples_for};

use super::body::Body;
use super::key_on;
use super::kinds::{Kind, kind};
use super::palm::PalmMute;
use super::strings::{Finger, Held, Played, Plucked, Slur, Stroke, Swinging};
use super::strum::{drawn, strings_of};

/// A finger hammered onto the string: from steel-string guitars
/// (AG-PT-set), how it changes with the interval from an electric one
/// (EG-IPT); see `tuning/guitar-slurs`.
pub(super) const HAMMER: Finger = Finger {
    carried: &[(200.0, -1.2), (600.0, -4.7), (1800.0, -8.0), (5400.0, -8.8)],
    fresh: &[
        (200.0, -15.5),
        (600.0, -12.3),
        (1800.0, -13.2),
        (5400.0, -13.8),
    ],
    wider: 3.6,
};

/// A finger pulled off the string: as far from [`HAMMER`] as on the electric
/// guitar.
pub(super) const PULL: Finger = Finger {
    carried: &[(200.0, -3.0), (600.0, -8.3), (1800.0, -1.9), (5400.0, -3.3)],
    fresh: &[
        (200.0, -29.9),
        (600.0, -20.2),
        (1800.0, -21.2),
        (5400.0, -15.7),
    ],
    wider: 3.9,
};

/// Over how many s a plucked note's loudness is taken.
const LOUDEST: f64 = 0.4;

/// A damped string is silent by then.
const DAMPED_BY: Micros = Micros(700_000);

/// A note of a run, from its step's start to its end.
struct Note {
    hz: f64,
    start: Micros,
    end: Micros,
    slurred: bool,
}

/// The notes of `steps`, and how long they last together.
fn notes_of(steps: &[Step]) -> (Vec<Note>, Micros) {
    let mut at = Micros(0);
    let mut notes = Vec::new();
    for step in steps {
        let start = at;
        match step {
            Step::Rest(length) => at.0 += length.0,
            Step::Note(note) => {
                at.0 += note.length.0;
                notes.push(Note {
                    hz: note.hz,
                    start,
                    end: at,
                    slurred: note.join == Join::Slur,
                });
            }
        }
    }
    (notes, at)
}

/// How long `steps` last, their last note let go over `release`.
fn lasting(notes: &[Note], steps: Micros, release: Micros) -> Micros {
    let released = notes.last().map_or(0, |note| note.end.0 + release.0);
    Micros(steps.0.max(released))
}

/// A run on a guitar's body before its level is set, and when its last
/// note starts.
pub(super) fn sound(
    guitar: &Guitar,
    steps: &[Step],
    seed: u64,
    release: Micros,
    sample_rate: u32,
) -> (Vec<f64>, Micros) {
    let (notes, steps) = notes_of(steps);
    let last = notes.last().map_or(Micros(0), |note| note.start);
    let palm = PalmMute::OFF;
    let sound = played(
        guitar,
        &notes,
        steps,
        None,
        palm,
        seed,
        release,
        sample_rate,
    );
    (sound, last)
}

/// The notes of `steps`, slurred on one string, each with its emphasis of
/// `emphases` and all under `palm`, before their level is set, and the first of them plucked alone on
/// that string, whose level they have.
pub(super) fn slurred(
    guitar: &Guitar,
    steps: &[Step],
    emphases: &[f64],
    palm: PalmMute,
    seed: u64,
    release: Micros,
    sample_rate: u32,
) -> (Vec<f64>, Played) {
    let (notes, steps) = notes_of(steps);
    let kind = kind(guitar.kind);
    let string = string_of(guitar, kind, &notes);
    let first = Stroke {
        string,
        hz: notes[0].hz,
        key: key_on(guitar, notes[0].hz),
        start: Micros(0),
        attack: guitar.attack.unwrap_or(GuitarAttack::Finger),
        strummed: false,
        // Its level is an open string's, as it is plucked as strongly.
        palm: PalmMute::OFF,
        emphasis: emphases[0],
        gain: 1.0,
        place: drawn(string, seed).place,
    };
    let alone = Played::new(kind, &[first], seed, sample_rate);
    let emphases = Some(emphases);
    let sound = played(
        guitar,
        &notes,
        steps,
        emphases,
        palm,
        seed,
        release,
        sample_rate,
    );
    (sound, alone)
}

/// `notes`, over `steps`, under `palm` on a guitar's body before their level is set. With
/// `emphases`, one for each, a string starts at the level of a stroke of gain 1,
/// else every pluck is evened to one loudness.
#[allow(clippy::too_many_arguments)]
fn played(
    guitar: &Guitar,
    notes: &[Note],
    steps: Micros,
    emphases: Option<&[f64]>,
    palm: PalmMute,
    seed: u64,
    release: Micros,
    sample_rate: u32,
) -> Vec<f64> {
    let kind = kind(guitar.kind);
    let rate = render_rate(sample_rate);
    let body = Body::new(kind.modes, rate);
    let total = samples_for(lasting(notes, steps, release), sample_rate) as usize;
    let count = total.div_ceil((sample_rate / rate) as usize);
    let mut force = vec![0.0; count];
    let sample = |at: Micros| samples_for(at, rate) as usize;
    let mut index = 0;
    for phrase in notes.chunk_by(|_, next| next.slurred) {
        let seed = match seed {
            0 => 0,
            _ => seed.wrapping_add(index as u64),
        };
        let emphases = emphases.map(|emphases| &emphases[index..]);
        let (from, sounding) = on_a_string(guitar, phrase, emphases, palm, seed, &body, rate, {
            |sounding, from, until| {
                sounding.pull_until(&mut force[from.min(count)..], until - from, rate);
            }
        });
        let damped = sample(phrase[phrase.len() - 1].end).max(from);
        // Let go before it slips off finger or pick, it is not plucked.
        if damped - from >= sounding.starts() {
            let until = (damped + sample(DAMPED_BY)).min(count);
            sounding.pull(&mut force[from.min(until)..until], damped - from, rate);
        }
        index += phrase.len();
    }
    let mut sound = body.board.radiate(&force);
    if rate != sample_rate {
        sound = double_rate(&sound);
    }
    sound.truncate(total);
    sound
}

/// Plays `phrase`, notes slurred together, on their string under `palm`, with their
/// `emphases` as [`played`]: hands each note but the last to `passes`, with the
/// samples it is on from and until, and returns the last with the one it is on from.
#[allow(clippy::too_many_arguments)]
fn on_a_string(
    guitar: &Guitar,
    phrase: &[Note],
    emphases: Option<&[f64]>,
    palm: PalmMute,
    seed: u64,
    body: &Body,
    rate: u32,
    mut passes: impl FnMut(&Plucked, usize, usize),
) -> (usize, Plucked) {
    let kind = kind(guitar.kind);
    let string = string_of(guitar, kind, phrase);
    let seeds = |i: usize| match seed {
        0 => 0,
        _ => seed.wrapping_add(i as u64),
    };
    let stroke = |i: usize, gain: f64| Stroke {
        string,
        hz: phrase[i].hz,
        key: key_on(guitar, phrase[i].hz),
        start: Micros(0),
        attack: guitar.attack.unwrap_or(GuitarAttack::Finger),
        strummed: false,
        palm,
        emphasis: emphases.map_or(0.0, |emphases| emphases[i]),
        gain,
        place: drawn(string, seeds(0)).place,
    };
    let pluck = |stroke: Stroke| Plucked::new(kind, body, &stroke, seeds(0), rate);
    // A muted string is plucked as strongly as an open one.
    let open = |i| Stroke {
        palm: PalmMute::OFF,
        ..stroke(i, 1.0)
    };
    let mut gains: Vec<f64> = (0..phrase.len())
        .map(|i| 1.0 / loudness(pluck(open(i)).held(), body, rate))
        .collect();
    if emphases.is_some() {
        let first = gains[0];
        gains.iter_mut().for_each(|gain| *gain /= first);
    }
    let mut sounding = pluck(stroke(0, gains[0]));
    // The notes slurred to follow the pluck as late as it slips off.
    let late = sounding.starts();
    let sample = |at: Micros| samples_for(at, rate) as usize;
    let mut from = sample(phrase[0].start);
    for (i, next) in phrase.iter().enumerate().skip(1) {
        let at = sample(next.start) + late;
        passes(&sounding, from, at);
        let rung = at - from - sounding.starts();
        let semitones = note_of(next.hz) - note_of(phrase[i - 1].hz);
        let slur = Slur {
            finger: if semitones > 0.0 { &HAMMER } else { &PULL },
            held: sounding.held(),
            after: rung as f64 / f64::from(rate),
            semitones: semitones.abs(),
            gain: gains[i] / gains[i - 1],
        };
        sounding = Plucked::slurred(kind, body, &stroke(i, gains[i]), &slur, seeds(i), rate);
        from = at;
    }
    (from, sounding)
}

/// How the string of [`slurred`] swings at its last note, and from how many s on.
pub(super) fn last_swinging(
    guitar: &Guitar,
    steps: &[Step],
    emphases: &[f64],
    palm: PalmMute,
    seed: u64,
    first: Swinging,
    sample_rate: u32,
) -> (f64, Swinging) {
    let (notes, _) = notes_of(steps);
    let rate = render_rate(sample_rate);
    let body = Body::new(kind(guitar.kind).modes, rate);
    let (from, last) = on_a_string(
        guitar,
        &notes,
        Some(emphases),
        palm,
        seed,
        &body,
        rate,
        |_, _, _| {},
    );
    (from as f64 / f64::from(rate), first.gone_over(last))
}

/// The string of `phrase`, notes slurred together: where the lowest of
/// them lies lowest on the neck.
fn string_of(guitar: &Guitar, kind: &Kind, phrase: &[Note]) -> usize {
    let keys = phrase.iter().map(|note| key_on(guitar, note.hz));
    let lowest = keys.fold(f64::INFINITY, math::min);
    strings_of(&[lowest], &kind.strings)[0]
}

/// How loud a string that starts with `held` is heard through `body`, as
/// the root mean square of its first [`LOUDEST`], K-weighted.
fn loudness(held: &[Held], body: &Body, rate: u32) -> f64 {
    let weight = weight_at(rate);
    let power = held.iter().map(|partial| {
        let (radiated, evened) = body.gains_at(partial.hz);
        let parts = partial.parts.iter().zip(partial.losses);
        let power = parts.map(|(part, loss)| {
            let falls = 2.0 * loss * LOUDEST;
            part * part / 2.0 * (1.0 - (-falls).exp()) / falls
        });
        power.sum::<f64>() * (radiated * evened).powi(2) * weight(partial.hz)
    });
    power.sum::<f64>().sqrt()
}
