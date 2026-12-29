//! The organ's runs: each note its own, held as the touch has it,
//! overlapping the next. Each pitch is rendered once, as long as it sounds
//! at most, and the notes are cut from it and placed.

use crate::renderer::Scratch;
use crate::sound::Step;
use crate::synth::run::{hold_peak, past_its_end, place};
use crate::time::{Micros, sample_from, samples_for};

use super::{Organ, OrganStops, OrganTouch, attack_point, key_of, render_note};

/// How long a note sounds on past where the next, of another pitch, starts,
/// fading out over that time, as a pipe speaks on after its key: its
/// release.
pub(crate) const RINGS_ON: Micros = Micros(80_000);

/// Shortest time a note sounds before it stops for a repeat of its pitch.
const MIN_HOLD: Micros = Micros(50_000);

/// Longest a note stops before a repeat of its pitch.
const MAX_REPEAT_GAP: Micros = Micros(1_000_000);

/// Share of its length a note sounds with [`OrganTouch::Detached`].
const DETACHED_SHARE: f64 = 0.8;

/// Lengths at most this apart count as one value of the unit of value.
const SAME_VALUE: Micros = Micros(1000);

/// A note's pitch, `hz`, and the place its data by key is read at,
/// `key`; notes equal in both are one pitch, rendered once.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Pressed {
    pub(crate) hz: f64,
    pub(crate) key: f64,
}

impl Pressed {
    fn bits(self) -> (u64, u64) {
        (self.hz.to_bits(), self.key.to_bits())
    }
}

/// A note of a run: its pitch, drawn from `seed`, from `start` for
/// `length`. Notes of a run follow one another; a gap between two is a
/// rest. It begins to sound `late` after its start; `held`, if given, is
/// how long [`OrganTouch::Articulated`] holds it at most, from its start.
/// One that `goes_on` into the next, of its ornament, is legato whatever the
/// touch.
#[derive(Clone, Copy)]
pub(crate) struct OrganNote {
    pub(crate) pressed: Pressed,
    pub(crate) seed: i64,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) late: Micros,
    /// How long after it begins to sound it is heard: it begins that much
    /// sooner.
    pub(crate) ahead: Micros,
    pub(crate) held: Option<Micros>,
    pub(crate) goes_on: bool,
}

impl OrganNote {
    /// When it begins to sound.
    fn sounds_from(&self) -> Micros {
        Micros(self.start.0.saturating_add(self.late.0 - self.ahead.0))
    }
}

/// A pitch of a run and its seed, rendered once for `length`.
pub(crate) struct OrganLayer {
    pub(crate) pressed: Pressed,
    pub(crate) seed: i64,
    pub(crate) length: Micros,
}

/// A note of a run as placed: `count` samples of its `layer` from the
/// run's sample `from` on, the last `fade` of them faded out.
pub(crate) struct PlacedNote {
    pub(crate) layer: usize,
    pub(crate) from: i64,
    pub(crate) count: i64,
    pub(crate) fade: i64,
    /// The sample of the run it is let go at.
    pub(crate) let_go: i64,
}

/// The rules of a run applied: what is rendered, and where each note is
/// placed, in the notes' order.
pub(crate) struct OrganPlan {
    pub(crate) layers: Vec<OrganLayer>,
    pub(crate) notes: Vec<PlacedNote>,
}

/// The rules of a run of `notes`, in order, joined by `touch`, at
/// `rate`: when each stops, by the unit of value of its section, a new one
/// from each of `sections` on; each pitch and seed rendered once, as long
/// as its longest note sounds up to `until`, counted from its start,
/// however late it sounds; each note placed up to the run's `length`. A
/// note without another right after it sounds on for `closing`, its
/// release, at most up to a repeat of its pitch.
pub(crate) fn plan(
    notes: &[OrganNote],
    sections: &[Micros],
    length: Micros,
    until: Micros,
    closing: Micros,
    touch: OrganTouch,
    rate: u32,
) -> OrganPlan {
    let held: Vec<Micros> = units(notes, sections)
        .into_iter()
        .enumerate()
        .map(|(k, unit)| end_of(notes, k, unit, touch))
        .collect();
    let ends: Vec<Micros> = held
        .iter()
        .enumerate()
        .map(|(k, &held)| Micros(held.0 + closes(notes, k, held, closing).0))
        .collect();
    let mut layers: Vec<OrganLayer> = Vec::new();
    let mut of_note = Vec::with_capacity(notes.len());
    for (k, note) in notes.iter().enumerate() {
        let sounds = Micros(ends[k].min(until).0 - note.start.0 + note.ahead.0);
        let found = layers
            .iter()
            .position(|l| l.pressed.bits() == note.pressed.bits() && l.seed == note.seed);
        let index = match found {
            Some(index) => {
                if sounds > layers[index].length {
                    layers[index].length = sounds;
                }
                index
            }
            None => {
                layers.push(OrganLayer {
                    pressed: note.pressed,
                    seed: note.seed,
                    length: sounds,
                });
                layers.len() - 1
            }
        };
        of_note.push(index);
    }
    for layer in &mut layers {
        layer.length = past_its_end(layer.length);
    }
    let sample = |time| sample_from(time, rate);
    let total = sample(length);
    let fade = samples_for(RINGS_ON, rate);
    let notes = notes
        .iter()
        .enumerate()
        .map(|(k, note)| {
            let layer = of_note[k];
            let from = sample(note.sounds_from());
            let to = total.min(sample(ends[k]));
            let count = (to - from)
                .max(0)
                .min(samples_for(layers[layer].length, rate));
            PlacedNote {
                layer,
                from,
                count,
                fade: if ends[k].0 == held[k].0 + RINGS_ON.0 {
                    // The whole of its release, to the sample.
                    sample(ends[k]) - sample(held[k])
                } else {
                    fade
                }
                .min(count),
                let_go: sample(held[k]),
            }
        })
        .collect();
    OrganPlan { layers, notes }
}

/// Appends the run of `steps`, already checked, to `out` at `rate`, its
/// notes of `organ` joined by its touch, each drawn from `seed`, the
/// last ringing out past the end; returns how many samples before its 0 it
/// starts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render(
    stops: &OrganStops,
    organ: Organ,
    steps: &[Step],
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let mut notes: Vec<OrganNote> = Vec::new();
    let mut at = Micros(0);
    for step in steps {
        let length = match step {
            Step::Note(note) => {
                let key = key_of(note.hz, note.key);
                let pressed = Pressed { hz: note.hz, key };
                let before = notes.iter().find(|before| before.pressed == pressed);
                let ahead = before.map_or_else(
                    || attack_point(stops, organ, note.hz, key, rate),
                    |before| before.ahead,
                );
                notes.push(OrganNote {
                    pressed,
                    seed,
                    start: at,
                    length: note.length,
                    late: Micros(0),
                    ahead,
                    held: None,
                    goes_on: false,
                });
                note.length
            }
            Step::Rest(length) => *length,
        };
        at = Micros(at.0 + length.0);
    }
    if let Some(last) = notes.last() {
        at = at.max(Micros(last.start.0 + last.length.0 + RINGS_ON.0));
    }
    let total = samples_for(at, rate) as usize;
    let start = out.len();
    if notes.is_empty() {
        out.resize(start + total, 0.0);
        return 0;
    }
    let planned = plan(
        &notes,
        &[],
        at,
        Micros(i64::MAX),
        RINGS_ON,
        organ.touch,
        rate,
    );
    let first = planned.notes.iter().map(|note| note.from).min();
    let lead_in = (-first.unwrap_or(0)).max(0);
    out.resize(start + total + lead_in as usize, 0.0);
    let layers: Vec<Vec<f32>> = planned
        .layers
        .iter()
        .map(|layer| {
            let mut samples = Vec::new();
            render_note(
                stops,
                organ,
                layer.pressed.hz,
                layer.pressed.key,
                layer.length,
                layer.seed,
                rate,
                scratch,
                &mut samples,
            );
            samples
        })
        .collect();
    let mix = &mut out[start..];
    for note in &planned.notes {
        let samples = &layers[note.layer];
        let count = note.count.min(samples.len() as i64);
        place(
            mix,
            samples,
            0,
            note.from + lead_in,
            count,
            note.fade.min(count),
            1.0,
            None,
        );
    }
    hold_peak(mix);
    lead_in as usize
}

/// The unit of value of each of `notes`, in order: that of the notes of
/// its section, the number of `sections` at or before its start
/// (Tontreffer's `_unitAt`).
fn units(notes: &[OrganNote], sections: &[Micros]) -> Vec<Micros> {
    let section = |note: &OrganNote| sections.iter().filter(|&&at| at <= note.start).count();
    notes
        .chunk_by(|a, b| section(a) == section(b))
        .flat_map(|notes| {
            let unit = unit_of_value(notes.iter().map(|note| note.length));
            notes.iter().map(move |_| unit)
        })
        .collect()
}

/// When the note at `k` of `notes`, of the unit of value `unit`, stops
/// with `touch`.
fn end_of(notes: &[OrganNote], k: usize, unit: Micros, touch: OrganTouch) -> Micros {
    let legato = legato_end(notes, k, unit);
    let note = &notes[k];
    // Short of the next, however much sooner that begins.
    let end = Micros(note.start.0 + note.length.0);
    let sooner = notes.get(k + 1).filter(|next| next.start == end);
    let sooner = sooner.map_or(0, |next| next.ahead.0);
    let held = match touch {
        _ if note.goes_on => None,
        OrganTouch::Legato => None,
        OrganTouch::Detached => Some(note.length.times(DETACHED_SHARE)),
        OrganTouch::Articulated => note.held,
    };
    held.map_or(legato, |held| {
        Micros(note.start.0 + held.0 - sooner).min(legato)
    })
}

/// When the note at `k` of `notes` stops legato: before a repeat of its
/// pitch right after it by [`repeat_gap`]; [`RINGS_ON`] past where a note
/// of another pitch right after it begins to sound; else, before a rest
/// and as the last, at its end.
fn legato_end(notes: &[OrganNote], k: usize, unit: Micros) -> Micros {
    let note = &notes[k];
    let end = Micros(note.start.0 + note.length.0);
    match notes.get(k + 1) {
        Some(next) if next.start == end && next.pressed == note.pressed => {
            Micros(end.0 - next.ahead.0 - repeat_gap(note.length, unit, note.late).0)
        }
        Some(next) if next.start == end => Micros(next.sounds_from().0 + RINGS_ON.0),
        // Sooner by as much as the repeat, but for a rest that has room for it.
        Some(next) if next.pressed == note.pressed => {
            let gap = repeat_gap(note.length, unit, note.late);
            let gap = gap.min(Micros(next.start.0 - end.0));
            end.min(Micros(next.start.0 - next.ahead.0 - gap.0))
        }
        _ => end,
    }
}

/// How long the note at `k` of `notes`, let go at `held`, sounds on for a
/// release of `closing`: not where another starts right after it, which
/// [`end_of`] joins it to, and at most up to a repeat of its pitch.
fn closes(notes: &[OrganNote], k: usize, held: Micros, closing: Micros) -> Micros {
    let note = &notes[k];
    let end = Micros(note.start.0.saturating_add(note.length.0));
    match notes.get(k + 1) {
        Some(next) if next.start == end => Micros(0),
        Some(next) if next.pressed == note.pressed => {
            closing.min(Micros((next.start.0 - next.ahead.0 - held.0).max(0)))
        }
        _ => closing,
    }
}

/// How long before a repeat of itself, `apart` after its start, a note
/// stops: half of `apart`, at most `unit` and [`MAX_REPEAT_GAP`], the
/// note sounding at least [`MIN_HOLD`] from `late` after its start on
/// (Dupré).
pub(crate) fn repeat_gap(apart: Micros, unit: Micros, late: Micros) -> Micros {
    let gap = Micros(apart.0 / 2).min(unit).min(MAX_REPEAT_GAP);
    let most = Micros(apart.0 - late.0 - MIN_HOLD.0);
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
pub(crate) fn unit_of_value(lengths: impl Iterator<Item = Micros>) -> Micros {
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
