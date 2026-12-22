//! The organ's runs: each note its own, held as the touch has it,
//! overlapping the next. Each pitch is rendered once, as long as it sounds
//! at most, and the notes are cut from it and placed.

use crate::renderer::Scratch;
use crate::sound::Step;
use crate::synth::run::{hold_peak, place, whole_seconds};
use crate::time::{Micros, samples_for};

use super::{OrganStops, OrganTouch, Registration, key_of, render_note};

/// How long a note sounds on past where the next, of another pitch, starts,
/// fading out over that time, as a pipe speaks on after its key.
const RINGS_ON: Micros = Micros(80_000);

/// Shortest time a note sounds before it stops for a repeat of its pitch.
const MIN_HOLD: Micros = Micros(50_000);

/// Longest a note stops before a repeat of its pitch.
const MAX_REPEAT_GAP: Micros = Micros(1_000_000);

/// Share of its length a note sounds with [`OrganTouch::Detached`].
const DETACHED_SHARE: f64 = 0.8;

/// Lengths at most this apart count as one value of the unit of value.
const SAME_VALUE: Micros = Micros(1000);

/// How long a note is rendered at least.
// parity: 72
const NOTE_LENGTH: Micros = Micros(1_500_000);

/// A step of a run: a note pressed, or a rest, from `start` for `length`.
struct Event {
    pressed: Option<Pressed>,
    start: Micros,
    length: Micros,
}

/// A note's pitch, `hz`, and the place its data by key is read at,
/// `key`; notes equal in both are one pitch, rendered once.
#[derive(Clone, Copy, PartialEq)]
struct Pressed {
    hz: f64,
    key: f64,
}

impl Pressed {
    fn bits(self) -> (u64, u64) {
        (self.hz.to_bits(), self.key.to_bits())
    }
}

/// Appends the run of `steps`, already checked, to `out` at `rate`, its
/// notes of `registration` joined by `touch`, each drawn from `seed`;
/// returns how many samples it appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render(
    stops: &OrganStops,
    registration: Registration,
    touch: OrganTouch,
    steps: &[Step],
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let mut events = Vec::new();
    let mut at = Micros(0);
    for step in steps {
        let (pressed, length) = match step {
            Step::Note(note) => (
                Some(Pressed {
                    hz: note.hz,
                    key: key_of(note.hz, note.key),
                }),
                note.length,
            ),
            Step::Rest(length) => (None, *length),
        };
        events.push(Event {
            pressed,
            start: at,
            length,
        });
        at = Micros(at.0 + length.0);
    }
    let total = samples_for(at, rate) as usize;
    let start = out.len();
    out.resize(start + total, 0.0);
    if events.iter().all(|event| event.pressed.is_none()) {
        return total;
    }
    let unit = unit_of_value(
        events
            .iter()
            .filter(|event| event.pressed.is_some())
            .map(|event| event.length),
    );
    let ends: Vec<Micros> = (0..events.len())
        .map(|k| end_of(&events, k, at, unit, touch))
        .collect();
    let mut longest: Vec<(Pressed, Micros)> = Vec::new();
    for (k, event) in events.iter().enumerate() {
        let Some(pressed) = event.pressed else {
            continue;
        };
        let sounds = Micros(ends[k].0 - event.start.0);
        match longest
            .iter_mut()
            .find(|(at, _)| at.bits() == pressed.bits())
        {
            Some((_, before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => longest.push((pressed, sounds)),
        }
    }
    let layers: Vec<(Pressed, Vec<f32>)> = longest
        .iter()
        .map(|&(pressed, sounds)| {
            let length = if sounds <= NOTE_LENGTH {
                NOTE_LENGTH
            } else {
                whole_seconds(sounds)
            };
            let mut samples = Vec::new();
            // parity: 42
            render_note(
                stops,
                registration,
                pressed.hz,
                pressed.key,
                length,
                seed,
                rate,
                scratch,
                &mut samples,
            );
            (pressed, samples)
        })
        .collect();
    let mix = &mut out[start..];
    let fade = samples_for(RINGS_ON, rate);
    for (k, event) in events.iter().enumerate() {
        let Some(pressed) = event.pressed else {
            continue;
        };
        let samples = &layers
            .iter()
            .find(|(at, _)| at.bits() == pressed.bits())
            .expect("rendered")
            .1;
        let from = samples_for(event.start, rate);
        let to = (total as i64).min(samples_for(ends[k], rate));
        let count = (to - from).max(0).min(samples.len() as i64);
        place(mix, samples, 0, from, count, fade.min(count), 1.0, None);
    }
    hold_peak(mix);
    total
}

/// When the note at `k` of `events`, a run `length` long of the unit of
/// value `unit`, stops with `touch`.
fn end_of(events: &[Event], k: usize, length: Micros, unit: Micros, touch: OrganTouch) -> Micros {
    let legato = legato_end(events, k, length, unit);
    match touch {
        OrganTouch::Detached => {
            let event = &events[k];
            // parity: 6
            let held = Micros(event.start.0 + event.length.times(DETACHED_SHARE).0);
            held.min(legato)
        }
        _ => legato,
    }
}

/// When the note at `k` of `events` stops legato: at the run's end if
/// last; before a repeat of its pitch by [`repeat_gap`]; [`RINGS_ON`] into
/// a note of another pitch; at its end before a rest.
fn legato_end(events: &[Event], k: usize, length: Micros, unit: Micros) -> Micros {
    if k == events.len() - 1 {
        return length;
    }
    let event = &events[k];
    let end = Micros(event.start.0 + event.length.0);
    match events[k + 1].pressed {
        Some(next) if Some(next) == event.pressed => {
            Micros(end.0 - repeat_gap(event.length, unit).0)
        }
        Some(_) => Micros(end.0 + RINGS_ON.0),
        None => end,
    }
}

/// How long before a repeat of itself, `apart` after its start, a note
/// stops: half of `apart`, at most `unit` and [`MAX_REPEAT_GAP`], the
/// note sounding at least [`MIN_HOLD`] (Dupré).
fn repeat_gap(apart: Micros, unit: Micros) -> Micros {
    let gap = Micros(apart.0 / 2).min(unit).min(MAX_REPEAT_GAP);
    let most = Micros(apart.0 - MIN_HOLD.0);
    if gap < most {
        gap
    } else if most.0 > 0 {
        most
    } else {
        Micros(0)
    }
}

/// The unit of value of notes of `lengths` (Dupré): the length with the
/// most others within [`SAME_VALUE`] of it, the shortest of those tied.
fn unit_of_value(lengths: impl Iterator<Item = Micros>) -> Micros {
    let mut sorted: Vec<Micros> = lengths.filter(|length| length.0 > 0).collect();
    sorted.sort();
    let (mut unit, mut most) = (Micros(0), 0);
    let (mut from, mut to) = (0, 0);
    for &length in &sorted {
        while sorted[from].0 < length.0 - SAME_VALUE.0 {
            from += 1;
        }
        while to < sorted.len() && sorted[to].0 <= length.0 + SAME_VALUE.0 {
            to += 1;
        }
        if to - from > most {
            (unit, most) = (length, to - from);
        }
    }
    unit
}
