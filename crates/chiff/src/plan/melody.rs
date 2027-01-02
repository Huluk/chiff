//! Melodies: a track's notes one after another.

use crate::error::Error;
use crate::instrument::organ::{self, Organ};
use crate::instrument::{
    Instrument, InstrumentKind, PalmMute, Phone, Swell, Voice, clarinet, flute, voice,
};
use crate::math;
use crate::plan::accent;
use crate::plan::clip::Clip;
use crate::plan::legato::{Step, StepNote};
use crate::plan::placement::{Glide, GoesOn, Placement, Skip};
use crate::plan::rules::{Heard, LEAD, coda, release, render_length, repeat_gap};
use crate::plan::slurred::{self, Ends, Slurred};
use crate::renderer::{MAX_NOTE, MAX_RUN};
use crate::signal::from_db;
use crate::sound::{Join, Note, Onset, Sound};
use crate::synth::run::{self, Articulation, LineNote};
use crate::time::{Micros, sample_at, samples_for};

/// A clip, the clip it goes on as, if any, and a placement of them, their
/// indices aside; its key and how many samples it is held, for its release.
pub(crate) struct Placed {
    pub(crate) clip: Clip,
    pub(crate) then: Option<Clip>,
    pub(crate) placement: Placement,
    pub(crate) let_go: Option<LetGo>,
}

/// The written key of a note and how many samples after its start it is let
/// go.
#[derive(Clone, Copy)]
pub(crate) struct LetGo {
    pub(crate) key: u8,
    pub(crate) held: usize,
}

/// A note of a melody, checked: its place in the track's events, its Hz,
/// written key, times, join, phone if not its voice's own, seed, emphasis, whether
/// it goes on into the next of its ornament, linear gain, its accent's linear gain and its metric weight, if it has one.
pub(crate) struct MelodyEvent {
    pub(crate) at: usize,
    pub(crate) hz: f64,
    /// Of the note it ornaments, else its own.
    pub(crate) written: f64,
    pub(crate) key: u8,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    pub(crate) phone: Option<Phone>,
    pub(crate) seed: u64,
    pub(crate) emphasis: f64,
    pub(crate) palm: PalmMute,
    pub(crate) swell: Swell,
    pub(crate) goes_on: bool,
    /// How long it counts as for a slur after it.
    pub(crate) counts_as: Micros,
    pub(crate) gain: f64,
    pub(crate) accent: f64,
    pub(crate) weight: Option<f64>,
}

impl MelodyEvent {
    /// As slurs need it.
    pub(crate) fn written_as(&self) -> slurred::Written {
        slurred::Written {
            hz: self.hz,
            start: self.start,
            length: self.length,
            join: self.join,
            upper: true,
        }
    }

    pub(crate) fn end(&self) -> Micros {
        Micros(self.start.0.saturating_add(self.length.0))
    }
}

/// `notes` in the order they start, events with equal starts in their
/// order in the track; [`Error::InvalidEvent`] at the first, by start,
/// that starts before the one before it ends: a melody plays one note at a
/// time (notes together are `Style::Harmony`'s).
pub(crate) fn in_order(mut notes: Vec<MelodyEvent>) -> Result<Vec<MelodyEvent>, Error> {
    notes.sort_by_key(|note| note.start);
    for pair in notes.windows(2) {
        if pair[1].start.0 - pair[0].start.0 < pair[0].length.0 {
            return Err(Error::InvalidEvent { at: pair[1].at });
        }
    }
    Ok(notes)
}

/// Starts anew the slurred notes among `notes`, in order, that repeat the pitch
/// before only for an ornament on either: they were written as another.
pub(crate) fn part_ornaments(notes: &mut [MelodyEvent]) {
    for k in 1..notes.len() {
        let (before, note) = (&notes[k - 1], &notes[k]);
        if note.join == Join::Slur && before.hz == note.hz && before.written != note.written {
            notes[k].join = Join::Auto;
        }
    }
}

/// Holds each of `notes`, in order, that the next is slurred to by its join up to
/// the start of that one. Whether all so slurred have a note of another pitch that
/// ends where they start, within [`slurred::TOUCHING`].
pub(crate) fn reach_slurs(notes: &mut [MelodyEvent]) -> bool {
    for k in 0..notes.len() {
        if notes[k].join != Join::Slur {
            continue;
        }
        let (hz, start) = (notes[k].hz, notes[k].start);
        let Some(before) = k.checked_sub(1).map(|k| &mut notes[k]) else {
            return false;
        };
        if before.hz == hz || start.0 - before.end().0 > slurred::TOUCHING.0 {
            return false;
        }
        before.length = Micros(start.0 - before.start.0);
    }
    true
}

/// The clips and placements of `notes`, in order, on `instrument` at
/// `rate`, each sounding on for `closing`, its release, after its end where
/// no other follows on it, or by a release of its own where it `lets_go`, the organ's unit of value counted anew at each of `sections`,
/// each placement's gain times `track_gain`, none sounding past
/// `ends` where the track ends there; its `clip` 0, the caller finding
/// its index when it gathers the clips. A note that sounds no sample has
/// no placement.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan(
    instrument: &Instrument,
    notes: &[MelodyEvent],
    sections: &[Micros],
    closing: Micros,
    lets_go: bool,
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
    heard: &Heard,
) -> Vec<Placed> {
    let mut placed = match instrument {
        Instrument::Flute(f) => {
            let alone = flute::alone(f.sound);
            winds(
                instrument,
                flute::run::ARTICULATION,
                |hz, emphasis| flute::attack_at(hz, emphasis, alone),
                notes,
                closing,
                track_gain,
                rate,
                ends,
                heard,
            )
        }
        Instrument::Clarinet(c) => winds(
            instrument,
            clarinet::run::articulation(c.sound),
            |hz, _| clarinet::attack_at(hz, c.sound),
            notes,
            closing,
            track_gain,
            rate,
            ends,
            heard,
        ),
        Instrument::Guitar(_) => {
            let plucked = |k| {
                one_by_one(
                    instrument, notes, k, closing, lets_go, track_gain, rate, ends, heard,
                )
            };
            strung(instrument, notes, lets_go, track_gain, rate, plucked)
        }
        Instrument::Organ(o) => pipes(o, notes, sections, closing, track_gain, rate, ends, heard),
        _ => notes
            .iter()
            .enumerate()
            .map(|(k, note)| {
                let plucked = one_by_one(
                    instrument, notes, k, closing, lets_go, track_gain, rate, ends, heard,
                );
                alone(note, plucked, rate)
            })
            .collect(),
    };
    placed.retain(|p| p.placement.count > 0);
    placed
}

/// `note` as placed by [`one_by_one`], its key let go at its written end, not
/// where it rings on into the next note.
fn alone(note: &MelodyEvent, (clip, placement): (Clip, Placement), rate: u32) -> Placed {
    let written = sample_at(note.end(), rate).saturating_sub(placement.at);
    let written = usize::try_from(written).unwrap_or(usize::MAX);
    let let_go = LetGo {
        key: note.key,
        held: placement.count.min(written),
    };
    Placed {
        clip,
        then: None,
        placement,
        let_go: Some(let_go),
    }
}

/// A guitar's `notes`, each as `plucked` alone, those slurred together one clip.
fn strung(
    guitar: &Instrument,
    notes: &[MelodyEvent],
    lets_go: bool,
    track_gain: f64,
    rate: u32,
    plucked: impl Fn(usize) -> (Clip, Placement),
) -> Vec<Placed> {
    let mut placed = Vec::with_capacity(notes.len());
    let mut from = 0;
    for string in notes.chunk_by(|_, next| next.join == Join::Slur) {
        let last = from + string.len() - 1;
        let first = alone(&notes[from], plucked(from), rate);
        if last == from {
            placed.push(first);
        } else {
            let slurred: Vec<Slurred> = string
                .iter()
                .map(|note| Slurred {
                    hz: note.hz,
                    start: note.start,
                    emphasis: note.emphasis,
                    level: note.gain * note.accent,
                })
                .collect();
            let begins = first.placement.at;
            let ends = alone(&notes[last], plucked(last), rate);
            let (palm, seed) = (notes[from].palm, notes[from].seed);
            let ends = Ends::of(&ends, lets_go);
            placed.push(slurred::placed(
                guitar, palm, &slurred, begins, ends, seed, track_gain, rate,
            ));
        }
        from = last + 1;
    }
    placed
}

/// How far a voice that repeats a pitch gets softer before the new note, in dB: it sings
/// on, as a silence within a vowel sounds broken.
const DIPS_DB: f64 = 6.0;

/// How long it takes to get softer and to come back, and how long before the note it is
/// softest, in µs: in proportion less where one of the two notes is shorter than
/// [`DIPS_WHOLE`].
const DIPS_OVER: f64 = 40_000.0;
const COMES_BACK: f64 = 45_000.0;
const SOFTEST: f64 = 15_000.0;
const DIPS_WHOLE: f64 = 200_000.0;

/// The changes of level within the line of `notes` that begins at `start`: to the gain of
/// each, as its pitch is reached, and a dip before one that repeats the pitch.
fn levels(notes: &[MelodyEvent], start: Micros, rate: u32) -> Vec<Glide> {
    let mut glides = Vec::new();
    let mut glide = |from: f64, over: f64, to: f64| {
        glides.push(Glide {
            at: samples_for(Micros(from.round() as i64), rate),
            over: samples_for(Micros(over.round() as i64), rate) as usize,
            to,
        });
    };
    for pair in notes.windows(2) {
        let (before, note) = (&pair[0], &pair[1]);
        let at = (note.start.0 - start.0) as f64;
        if note.hz == before.hz {
            let shorter = before.length.min(note.length).0 as f64;
            let share = math::min(1.0, shorter / DIPS_WHOLE);
            let softest = at - SOFTEST * share;
            let over = DIPS_OVER * share;
            let low = math::min(before.gain, note.gain) * from_db(-DIPS_DB);
            glide(softest - over, over, low);
            glide(softest, COMES_BACK * share, note.gain);
        } else if note.gain != before.gain {
            let over = voice::GLIDE.0 as f64;
            glide(at - over / 2.0, over, note.gain);
        }
    }
    glides
}

/// A melody sung by `voice`, each of its legato lines one clip, sung from
/// its first note's seed as `voice::run` sings it, placed whole: it
/// fades itself out. A note of another gain than the one before is reached
/// as its pitch is, in the same glide, one that repeats the pitch after a dip. [`Error::InvalidLength`] at a line's
/// first note where the line is longer than `MAX_RUN`. With `closes`,
/// a line fades out after its end, not up to it. A line that sounds no
/// sample has no placement.
pub(crate) fn sung(
    voice: &Voice,
    notes: &[MelodyEvent],
    closes: bool,
    track_gain: f64,
    rate: u32,
) -> Result<Vec<Placed>, Error> {
    let mut steps = Vec::with_capacity(notes.len());
    let mut end = Micros(0);
    for note in notes {
        if note.start > end {
            steps.push(Step::Rest(Micros(note.start.0 - end.0)));
        }
        steps.push(Step::Note(StepNote {
            hz: note.hz,
            length: note.length,
            join: note.join,
            phone: note.phone,
        }));
        end = note.end();
    }
    let seeds: Vec<i64> = notes.iter().map(|note| note.seed as i64).collect();
    let mut notes = notes;
    let mut placed = Vec::new();
    for line in voice::lines(voice, &steps, closes, |k| seeds[k]) {
        let (own, rest) = notes.split_at(line.notes);
        notes = rest;
        let last = own.last().expect("a line of notes");
        let from = line.start.0 + line.ahead.0;
        let length = line.legato.length().min(Micros(last.end().0 - from));
        if length > MAX_RUN {
            return Err(Error::InvalidLength {
                length,
                at: Some(own[0].at),
            });
        }
        let clip = Clip::legato(line.legato, rate);
        // One of no length does not sound, whatever its voice takes to set in, but
        // for what the room adds.
        if samples_for(length, rate) == 0 && voice::tail(voice, rate) == 0 {
            continue;
        }
        let glides = levels(own, line.start, rate);
        let at = sample_at(line.start, rate);
        placed.push(Placed {
            placement: Placement {
                clip: 0,
                at,
                skip: Skip::At(0),
                count: clip.samples(),
                gain: track_gain,
                level: own[0].gain,
                glides,
                fade_out: 0,
                goes_on: None,
                release: false,
            },
            clip,
            then: None,
            let_go: Some(LetGo {
                key: last.key,
                held: (sample_at(Micros(from + length.0), rate) - at) as usize,
            }),
        });
    }
    Ok(placed)
}

/// How late the note at `k` of `notes` starts on `kind`, by its weight: on
/// time where it is all the melody, no rest before it.
fn late(kind: InstrumentKind, notes: &[MelodyEvent], k: usize) -> Micros {
    let note = &notes[k];
    match note.weight {
        Some(weight) if accent::by_time(kind) && (notes.len() > 1 || note.start > LEAD) => {
            accent::delay(kind, weight, note.length)
        }
        _ => Micros(0),
    }
}

/// A melody of the organ by the rules of `organ::run::plan`,
/// its downbeats late, its weak beats held short where articulated:
/// each pitch, written key, opening of the swell box and seed one clip, rendered as long as its
/// longest note sounds up to `ends`; each note placed as `organ::run` places it,
/// cut where it stops and faded out there over the time a pipe speaks on
/// (`RINGS_ON` of `organ::run`), over `closing` after its end where none
/// follows on it.
#[allow(clippy::too_many_arguments)]
fn pipes(
    organ: &Organ,
    notes: &[MelodyEvent],
    sections: &[Micros],
    closing: Micros,
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
    heard: &Heard,
) -> Vec<Placed> {
    let line: Vec<organ::run::OrganNote> = notes
        .iter()
        .enumerate()
        .map(|(k, note)| organ::run::OrganNote {
            pressed: organ::run::Pressed {
                hz: note.hz,
                key: organ::key_of(note.hz, Some(note.key)),
            },
            swell: note.swell,
            seed: note.seed as i64,
            start: note.start,
            length: note.length,
            late: late(InstrumentKind::Organ, notes, k),
            ahead: heard.after(&played(&Instrument::Organ(*organ), note)),
            goes_on: note.goes_on,
            held: note
                .weight
                .filter(|&weight| weight < 0.5)
                .map(|weight| accent::hold(weight, note.length)),
        })
        .collect();
    let end = notes.last().map_or(Micros(0), MelodyEvent::end);
    let end = Micros(end.0.saturating_add(closing.0));
    let until = ends.map_or(Micros(i64::MAX), |(_, ends)| ends);
    let planned = organ::run::plan(&line, sections, end, until, closing, organ.touch, rate);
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
                .swell(layer.swell)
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
            Placed {
                clip: clips[note.layer].clone(),
                then: None,
                placement: Placement {
                    clip: 0,
                    at: u64::try_from(note.from).unwrap_or(0),
                    skip: Skip::At(0),
                    count,
                    gain: event.gain * track_gain,
                    level: 1.0,
                    glides: Vec::new(),
                    fade_out: usize::try_from(note.fade).unwrap_or(0).min(count),
                    goes_on: None,
                    release: false,
                },
                let_go: Some(LetGo {
                    key: event.key,
                    held: usize::try_from(note.let_go - note.from).unwrap_or(0),
                }),
            }
        })
        .collect()
}

/// `note` on `instrument`, as [`Heard::after`] asks for it.
fn played(instrument: &Instrument, note: &MelodyEvent) -> Note {
    let sound = Note::new(instrument.clone(), note.hz, note.length)
        .seed(note.seed)
        .emphasis(note.emphasis)
        .palm_mute(note.palm)
        .swell(note.swell);
    match instrument {
        Instrument::Organ(_) => sound.key(note.key),
        _ => sound,
    }
}

/// How long a note rings on past the start of the next on an instrument
/// of several notes at once (Tontreffer's `legatoOverlap`).
const LEGATO_OVERLAP: Micros = Micros(60_000);

/// Whether notes of `kind` sound several at once: a note rings on into
/// the next and into a rest after it, as a string does.
fn rings_on(kind: InstrumentKind) -> bool {
    matches!(
        kind,
        InstrumentKind::Piano
            | InstrumentKind::Harp
            | InstrumentKind::Harpsichord
            | InstrumentKind::Guitar
            | InstrumentKind::PluckedCello
    )
}

/// The note at `k` of `notes`, in order, on an instrument without runs, as
/// Tontreffer's `SequenceRequest` plays it: held to where the next starts,
/// on an instrument of several notes at once [`LEGATO_OVERLAP`] past it
/// and through a rest up to the next; before a repeat of its pitch, but on
/// the harp, stopping [`repeat_gap`] early; faded out by its release
/// where it stops, or, where nothing follows on it, after it over
/// `closing`, up to the next at most; at `ends` at the latest.
#[allow(clippy::too_many_arguments)]
fn one_by_one(
    instrument: &Instrument,
    notes: &[MelodyEvent],
    k: usize,
    closing: Micros,
    lets_go: bool,
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
    heard: &Heard,
) -> (Clip, Placement) {
    let note = &notes[k];
    let kind = instrument.kind();
    let several = rings_on(kind);
    let overlap = if several { LEGATO_OVERLAP.0 } else { 0 };
    let end = note.end();
    let ahead = heard.after(&played(instrument, note));
    // Where the next begins, for it to be heard on time.
    let begins =
        |next: &MelodyEvent| Micros(next.start.0 - heard.after(&played(instrument, next)).0);
    let stops = match notes.get(k + 1) {
        None => end,
        Some(next) => {
            // A harp's string rings on until it is plucked again, and under
            // the new pluck: no finger silences it before.
            let repeat = next.hz.to_bits() == note.hz.to_bits() && kind != InstrumentKind::Harp;
            let apart = next.start.0 - note.start.0;
            let begins = begins(next);
            if next.start != end && !several {
                end.min(begins)
            } else if repeat {
                Micros(begins.0 - repeat_gap(kind, lets_go, Micros(apart)).0)
            } else {
                Micros(begins.0.saturating_add(overlap))
            }
        }
    };
    let (start, stops) = match note.weight {
        Some(weight) if accent::by_time(kind) => (
            Micros(note.start.0 + late(kind, notes, k).0 - ahead.0),
            accent::stops(weight, note.start, note.length, stops),
        ),
        _ => (Micros(note.start.0 - ahead.0), stops),
    };
    let last = notes.last().map_or(end, MelodyEvent::end);
    let last = ends.map_or(last, |(_, ends)| last.min(ends));
    let stops = Micros(stops.0.min(last.0).max(start.0));
    let joined = notes.get(k + 1).is_some_and(|next| next.start == end);
    let next = notes.get(k + 1).map(begins);
    let room = match (next, ends) {
        // Joined to the next, also where it stops early for it.
        _ if joined => Micros(0),
        (Some(next), Some((_, ends))) => Micros(next.min(ends).0 - stops.0),
        (Some(until), None) | (None, Some((_, until))) => Micros(until.0 - stops.0),
        (None, None) => Micros(i64::MAX),
    };
    let room = room.max(Micros(0));
    let (after, fade) = run::ending(closing, room, release(kind));
    let held = Micros(stops.0 + after.0 - start.0);
    let at = sample_at(start, rate);
    // A cello's clip rings out by itself from where its bow leaves.
    let bowed = kind == InstrumentKind::Cello;
    let rings_out = bowed && closing.0 > 0 && after == closing;
    let played = if bowed {
        Micros(stops.0 - start.0)
    } else {
        held
    };
    let capped = played.0.saturating_add(coda(kind).0) > MAX_NOTE.0;
    let count = if capped {
        usize::MAX
    } else {
        usize::try_from(sample_at(Micros(start.0 + held.0), rate) - at).unwrap_or(usize::MAX)
    };
    let fade_out = if capped || rings_out {
        0
    } else {
        usize::try_from(sample_at(fade, rate)).unwrap_or(usize::MAX)
    };
    let sound = Note::new(instrument.clone(), note.hz, render_length(kind, played))
        .seed(note.seed)
        .emphasis(note.emphasis)
        .palm_mute(note.palm)
        .swell(note.swell);
    (
        Clip::new(Sound::Note(sound), rate),
        Placement {
            clip: 0,
            at,
            skip: Skip::At(0),
            count,
            gain: note.gain * note.accent * track_gain,
            level: 1.0,
            glides: Vec::new(),
            fade_out: fade_out.min(count),
            goes_on: None,
            release: false,
        },
    )
}

/// A melody of a wind by the rules of its runs (`articulation`), each
/// note a placement of its pitch at the attack it speaks with: a tongued
/// one quicker than the instrument's own as its start alone, going on as
/// the note of its own attack where it sounds into their crossfade
/// ([`GoesOn`]); a slurred one read from its entry, rising in, at a
/// rising zero crossing within a period. The clarinet's notes of their own
/// attack are rendered as long as its runs render them. A note nothing
/// follows on fades out over `closing` after its end. Nothing sounds past
/// `ends`.
#[allow(clippy::too_many_arguments)]
fn winds(
    instrument: &Instrument,
    articulation: &Articulation,
    attack_at: impl Fn(f64, f64) -> Micros,
    notes: &[MelodyEvent],
    closing: Micros,
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
    heard: &Heard,
) -> Vec<Placed> {
    let limit = articulation.slur_limit;
    // The rule of a run, but for the notes of an ornament.
    let join = |k: usize| {
        let (Some(before), note) = (k.checked_sub(1).map(|k| &notes[k]), &notes[k]) else {
            return notes[k].join;
        };
        let follows = before.hz != note.hz && before.end() == note.start;
        if note.join != Join::Auto || !follows {
            note.join
        } else if before.goes_on {
            Join::Slur
        } else if before.length < limit && before.counts_as >= limit && note.length >= limit {
            let attack = attack_at(note.hz, note.emphasis);
            let attack_fraction = run::tongued_share(note.length, attack, true, articulation);
            Join::Onset(Onset::Tongued { attack_fraction })
        } else {
            note.join
        }
    };
    let line: Vec<LineNote> = notes
        .iter()
        .enumerate()
        .map(|(k, note)| LineNote {
            hz: note.hz,
            start: note.start,
            length: note.length,
            join: join(k),
            seed: note.seed,
            emphasis: note.emphasis,
        })
        .collect();
    let end = notes
        .iter()
        .map(MelodyEvent::end)
        .max()
        .map_or(Micros(0), |end| Micros(end.0.saturating_add(closing.0)));
    let total = sample_at(end, rate);
    let (total, until) = ends.map_or((total, end), |(at, ends)| (total.min(at), end.min(ends)));
    let total = i64::try_from(total).unwrap_or(i64::MAX);
    let planned = run::plan(
        &line,
        total,
        until,
        closing,
        articulation,
        rate,
        attack_at,
        &|hz, share, emphasis| {
            let onset = Onset::Tongued {
                attack_fraction: share,
            };
            // It does not hang on the length.
            let note = Note::new(instrument.clone(), hz, Micros(1));
            heard.after(&note.emphasis(emphasis).onset(onset))
        },
    );
    let kind = instrument.kind();
    let clips: Vec<Clip> = planned
        .layers
        .iter()
        .map(|layer| {
            let played = layer.voicing;
            let note = |length| {
                Note::new(instrument.clone(), played.hz, length)
                    .seed(played.seed)
                    .emphasis(played.emphasis)
            };
            if layer.share == 1.0 {
                let length = render_length(kind, layer.sounds);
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
        let capped = note.sounds.0.saturating_add(coda(kind).0) > MAX_NOTE.0;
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
            gain: event.gain * event.accent * track_gain,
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
            goes_on: None,
            release: false,
        };
        let let_go = Some(LetGo {
            key: event.key,
            held: usize::try_from(note.let_go - note.from).unwrap_or(0),
        });
        let start = &clips[note.layer];
        let latest = note.entry.map_or(0, |(from, within)| from + within);
        let from = samples_for(articulation.tongued_start, rate);
        let Some(own) = note
            .own
            .filter(|_| placement.count > (from - latest).max(0) as usize)
        else {
            placed.push(Placed {
                clip: start.clone(),
                then: None,
                placement,
                let_go,
            });
            continue;
        };
        let over =
            samples_for(articulation.tongued_crossfade, rate).min(start.samples() as i64 - from);
        let goes_on = GoesOn {
            clip: 0,
            from: from as usize,
            over: over.max(0) as usize,
        };
        placed.push(Placed {
            clip: start.clone(),
            then: Some(clips[own].clone()),
            placement: Placement {
                goes_on: Some(goes_on),
                ..placement
            },
            let_go,
        });
    }
    placed
}
