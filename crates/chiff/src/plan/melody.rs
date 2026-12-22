//! Melodies: a track's notes one after another.

use crate::error::Error;
use crate::instrument::organ::{self, Organ};
use crate::instrument::{Instrument, InstrumentKind, clarinet, flute};
use crate::plan::accent;
use crate::plan::clip::Clip;
use crate::plan::placement::{Glide, Placement, Skip};
use crate::plan::rules::{MAX_CLIP, coda, release, render_length};
use crate::sound::{Join, Note, Onset, Sound};
use crate::synth::run::{self, Articulation, LineNote};
use crate::time::{Micros, sample_at, samples_for};

/// A note of a melody, checked: its place in the track's events, its Hz,
/// written key, times, join, seed, linear gain (its accent's in it) and
/// metric weight.
pub(crate) struct MelodyEvent {
    pub(crate) at: usize,
    pub(crate) hz: f64,
    pub(crate) key: u8,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    pub(crate) seed: u64,
    pub(crate) gain: f64,
    pub(crate) weight: f64,
}

impl MelodyEvent {
    fn end(&self) -> Micros {
        Micros(self.start.0.saturating_add(self.length.0))
    }
}

/// `notes` in the order they start, events with equal starts in their
/// order in the track; [`Error::InvalidEvent`] at the first, by start,
/// that starts before the one before it ends: a melody plays one note at a
/// time.
pub(crate) fn in_order(mut notes: Vec<MelodyEvent>) -> Result<Vec<MelodyEvent>, Error> {
    notes.sort_by_key(|note| note.start);
    for pair in notes.windows(2) {
        if pair[1].start.0 - pair[0].start.0 < pair[0].length.0 {
            return Err(Error::InvalidEvent { at: pair[1].at });
        }
    }
    Ok(notes)
}

/// The clips and placements of `notes`, in order, on `instrument` at
/// `rate`, each placement's gain times `track_gain`, none sounding past
/// `ends` where the track ends there; its `clip` 0, the caller finding
/// its index when it gathers the clips. A note that sounds no sample has
/// no placement.
pub(crate) fn plan(
    instrument: &Instrument,
    notes: &[MelodyEvent],
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> Vec<(Clip, Placement)> {
    let mut placed = match instrument {
        Instrument::Flute(f) => {
            let alone = flute::alone(f.sound);
            winds(
                instrument,
                flute::run::ARTICULATION,
                |hz| flute::attack_at(hz, alone),
                notes,
                track_gain,
                rate,
                ends,
            )
        }
        Instrument::Clarinet(_) => winds(
            instrument,
            clarinet::run::ARTICULATION,
            clarinet::attack_at,
            notes,
            track_gain,
            rate,
            ends,
        ),
        Instrument::Organ(o) => pipes(o, notes, track_gain, rate, ends),
        _ => notes
            .iter()
            .enumerate()
            .map(|(k, _)| one_by_one(instrument, notes, k, track_gain, rate, ends))
            .collect(),
    };
    placed.retain(|(_, p)| p.count > 0);
    placed
}

/// A melody of the organ by the rules of its runs (`organ::run::plan`):
/// each pitch, written key and seed one clip, rendered as long as the runs
/// render it (1.5 s, a longer one in whole seconds, as long as its longest
/// note sounds up to `ends`); each note placed as the runs place it,
/// cut where it stops and faded out there over the time a pipe speaks on
/// (`RINGS_ON` of `organ::run`).
fn pipes(
    organ: &Organ,
    notes: &[MelodyEvent],
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> Vec<(Clip, Placement)> {
    let line: Vec<organ::run::OrganNote> = notes
        .iter()
        .map(|note| organ::run::OrganNote {
            pressed: organ::run::Pressed {
                hz: note.hz,
                key: organ::key_of(note.hz, Some(note.key)),
            },
            seed: note.seed as i64,
            start: note.start,
            length: note.length,
        })
        .collect();
    let end = notes.last().map_or(Micros(0), MelodyEvent::end);
    let until = ends.map_or(Micros(i64::MAX), |(_, ends)| ends);
    let planned = organ::run::plan(&line, end, until, organ.touch, rate);
    let clips: Vec<Clip> = planned
        .layers
        .iter()
        .enumerate()
        .map(|(i, layer)| {
            let first = planned
                .notes
                .iter()
                .position(|note| note.layer == i)
                .expect("a layer of a note");
            let note = Note::new(Instrument::Organ(*organ), layer.pressed.hz, layer.length)
                .seed(layer.seed as u64)
                .key(notes[first].key);
            Clip::new(Sound::Note(note), rate)
        })
        .collect();
    planned
        .notes
        .iter()
        .zip(notes)
        .map(|(note, event)| {
            let count = usize::try_from(note.count).unwrap_or(0);
            (
                clips[note.layer].clone(),
                Placement {
                    clip: 0,
                    at: u64::try_from(note.from).unwrap_or(0),
                    skip: Skip::At(0),
                    count,
                    gain: event.gain * track_gain,
                    level: 1.0,
                    glides: Vec::new(),
                    fade_out: usize::try_from(note.fade).unwrap_or(0).min(count),
                },
            )
        })
        .collect()
}

/// How long a note rings on past the start of the next on an instrument
/// of several notes at once (Tontreffer's `legatoOverlap`).
const LEGATO_OVERLAP: Micros = Micros(60_000);

/// How long before a repeat of its pitch a note stops, so that the repeat
/// is heard struck again (Tontreffer's `repeatAttackGap`).
const REPEAT_GAP: Micros = Micros(50_000);

/// Whether notes of `kind` sound several at once: a note rings on into
/// the next and into a rest after it, as a string does.
fn rings_on(kind: InstrumentKind) -> bool {
    matches!(
        kind,
        InstrumentKind::Piano
            | InstrumentKind::Harp
            | InstrumentKind::Harpsichord
            | InstrumentKind::Guitar
    )
}

/// The note at `k` of `notes`, in order, on an instrument without runs, as
/// Tontreffer's `SequenceRequest` plays it: held to where the next starts,
/// on an instrument of several notes at once [`LEGATO_OVERLAP`] past it
/// and through a rest up to the next; before a repeat of its pitch
/// stopping [`REPEAT_GAP`] early, right before it a quarter of its
/// length where that is at most twice the gap; faded out by its release
/// where it stops, at `ends` at the latest.
fn one_by_one(
    instrument: &Instrument,
    notes: &[MelodyEvent],
    k: usize,
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> (Clip, Placement) {
    let note = &notes[k];
    let kind = instrument.kind();
    let several = rings_on(kind);
    let overlap = if several { LEGATO_OVERLAP.0 } else { 0 };
    let end = note.end();
    let gap = if note.length.0 > 2 * REPEAT_GAP.0 {
        REPEAT_GAP.0
    } else {
        note.length.0 / 4
    };
    let stops = match notes.get(k + 1) {
        None => end,
        Some(next) => {
            let repeat = next.hz.to_bits() == note.hz.to_bits();
            if next.start == end {
                if repeat {
                    Micros(end.0 - gap)
                } else {
                    Micros(end.0.saturating_add(overlap))
                }
            } else if !several {
                end
            } else if repeat {
                Micros(next.start.0 - REPEAT_GAP.0)
            } else {
                Micros(next.start.0.saturating_add(overlap))
            }
        }
    };
    let (start, stops) = if accent::by_time(kind) {
        let late = if notes.len() > 1 || note.start > Micros(0) {
            accent::delay(note.weight, note.length)
        } else {
            Micros(0)
        };
        (
            Micros(note.start.0 + late.0),
            accent::stops(note.weight, note.start, note.length, stops),
        )
    } else {
        (note.start, stops)
    };
    let last = notes.last().map_or(end, MelodyEvent::end);
    let last = ends.map_or(last, |(_, ends)| last.min(ends));
    let held = Micros(stops.0.min(last.0).max(start.0) - start.0);
    let at = sample_at(start, rate);
    let capped = held.0.saturating_add(coda(kind).0) > MAX_CLIP.0;
    let count = if capped {
        usize::MAX
    } else {
        usize::try_from(sample_at(Micros(start.0 + held.0), rate) - at).unwrap_or(usize::MAX)
    };
    let fade_out = if capped {
        0
    } else {
        usize::try_from(sample_at(release(kind), rate)).unwrap_or(usize::MAX)
    };
    let sound = Note::new(instrument.clone(), note.hz, render_length(kind, held)).seed(note.seed);
    (
        Clip::new(Sound::Note(sound), rate),
        Placement {
            clip: 0,
            at,
            skip: Skip::At(0),
            count,
            gain: note.gain * track_gain,
            level: 1.0,
            glides: Vec::new(),
            fade_out: fade_out.min(count),
        },
    )
}

/// A melody of a wind by the rules of its runs (`articulation`), each
/// note a placement of its pitch at the attack it speaks with: a tongued
/// one quicker than the instrument's own as its start alone, going on as
/// the note of its own attack in a second placement where it sounds into
/// their crossfade, the two crossfading by glides; a slurred one read from
/// its entry, rising in, at a rising zero crossing within a period unless
/// it goes on, the two then read from the same sample. The clarinet's
/// notes of their own attack are rendered as long as its runs render
/// them. Nothing sounds past `ends`.
#[allow(clippy::too_many_arguments)]
fn winds(
    instrument: &Instrument,
    articulation: &Articulation,
    attack_at: impl Fn(f64) -> Micros,
    notes: &[MelodyEvent],
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> Vec<(Clip, Placement)> {
    let line: Vec<LineNote> = notes
        .iter()
        .map(|note| LineNote {
            hz: note.hz,
            start: note.start,
            length: note.length,
            join: note.join,
            seed: note.seed,
        })
        .collect();
    let end = notes.last().map_or(Micros(0), MelodyEvent::end);
    let total = sample_at(end, rate);
    let (total, until) = ends.map_or((total, end), |(at, ends)| (total.min(at), end.min(ends)));
    let total = i64::try_from(total).unwrap_or(i64::MAX);
    let planned = run::plan(&line, total, until, articulation, rate, attack_at);
    let kind = instrument.kind();
    let clips: Vec<Clip> = planned
        .layers
        .iter()
        .map(|layer| {
            let note = |length| Note::new(instrument.clone(), layer.hz, length).seed(layer.seed);
            if layer.share == 1.0 {
                let length = match kind {
                    InstrumentKind::Clarinet => run::own_length(articulation, layer.sounds),
                    _ => render_length(kind, layer.sounds),
                };
                Clip::new(Sound::Note(note(length)), rate)
            } else {
                let length = run::tongued_length(articulation);
                let onset = Onset::Tongued {
                    attack_fraction: layer.share,
                };
                Clip::start(note(length).onset(onset), rate)
            }
        })
        .collect();
    let mut placed = Vec::new();
    for (note, event) in planned.notes.iter().zip(notes) {
        let capped = note.sounds.0.saturating_add(coda(kind).0) > MAX_CLIP.0;
        let count = if capped {
            usize::MAX
        } else {
            usize::try_from((note.to - note.from).max(0)).unwrap_or(0)
        };
        let fade_out = if capped {
            0
        } else {
            usize::try_from(note.fade.max(0)).unwrap_or(0).min(count)
        };
        let skip = match note.entry {
            None => Skip::At(0),
            Some((from, _)) if note.own.is_some() => Skip::At(from as usize),
            Some((from, within)) => Skip::RisingFrom {
                from: from as usize,
                within: within as usize,
            },
        };
        let placement = Placement {
            clip: 0,
            at: note.from.max(0) as u64,
            skip,
            count,
            gain: event.gain * track_gain,
            level: if note.glide.is_some() { 0.0 } else { 1.0 },
            glides: note
                .glide
                .map(|over| Glide {
                    at: 0,
                    over: over as usize,
                    to: 1.0,
                })
                .into_iter()
                .collect(),
            fade_out,
        };
        let start = &clips[note.layer];
        let read = note.entry.map_or(0, |(from, _)| from);
        let from = samples_for(articulation.tongued_start, rate);
        let Some(own) = note
            .own
            .filter(|_| placement.count > (from - read).max(0) as usize)
        else {
            placed.push((start.clone(), placement));
            continue;
        };
        let over =
            samples_for(articulation.tongued_crossfade, rate).min(start.samples() as i64 - from);
        let crossfade = |to| Glide {
            at: from - read,
            over: over.max(0) as usize,
            to,
        };
        let left = start.samples().saturating_sub(read as usize);
        let (count, fade_out) = if placement.count <= left {
            (placement.count, placement.fade_out)
        } else {
            (left, 0)
        };
        let mut glides = placement.glides.clone();
        glides.push(crossfade(0.0));
        placed.push((
            start.clone(),
            Placement {
                count,
                fade_out,
                glides,
                ..placement.clone()
            },
        ));
        placed.push((
            clips[own].clone(),
            Placement {
                level: 0.0,
                glides: vec![crossfade(1.0)],
                ..placement
            },
        ));
    }
    placed
}
