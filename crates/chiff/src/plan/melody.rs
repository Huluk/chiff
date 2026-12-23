//! Melodies: a track's notes one after another.

use crate::error::Error;
use crate::instrument::organ::{self, Organ};
use crate::instrument::{Instrument, InstrumentKind, Phone, Piano, Voice, clarinet, flute, voice};
use crate::plan::accent;
use crate::plan::clip::{Clip, run_length};
use crate::plan::expression::{self, PHRASE_GAP, Part, Phrasing};
use crate::plan::placement::{Glide, GoesOn, Placement, Skip};
use crate::plan::rules::{coda, release, render_length};
use crate::renderer::{MAX_NOTE, MAX_RUN};
use crate::signal::{from_db, power_db};
use crate::sound::{Join, Note, Onset, Sound, Step, StepNote};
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
/// written key, times, join, phone if not its voice's own, seed, linear
/// gain, its accent's linear gain and its metric weight, if it has one; the
/// number its chance variation is drawn from, how hard it is struck and
/// to when the pedal holds it, where they are set.
pub(crate) struct MelodyEvent {
    pub(crate) at: usize,
    pub(crate) hz: f64,
    pub(crate) key: u8,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    pub(crate) phone: Option<Phone>,
    pub(crate) seed: u64,
    pub(crate) gain: f64,
    pub(crate) accent: f64,
    pub(crate) weight: Option<f64>,
    pub(crate) chance: u64,
    pub(crate) emphasis: Option<f64>,
    pub(crate) rings: Option<Micros>,
}

impl MelodyEvent {
    fn end(&self) -> Micros {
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

/// `notes` as a melody line.
pub(crate) fn line_of(notes: &[MelodyEvent]) -> Vec<expression::LineNote> {
    notes
        .iter()
        .map(|note| expression::LineNote {
            start: note.start,
            end: note.end(),
            key: note.key,
        })
        .collect()
}

/// Gives each of `notes`, in order, on the piano the level and the emphasis
/// of an improvised expression.
pub(crate) fn shape(notes: &mut [MelodyEvent]) {
    let phrasing = Phrasing::of(line_of(notes), PHRASE_GAP);
    for note in notes {
        let db = phrasing.level_db(note.start, note.key, Part::Melody, note.chance);
        note.accent *= from_db(db);
        let level = note.gain * note.accent;
        note.emphasis = Some(expression::emphasis(power_db(level * level)));
    }
}

/// The clips and placements of `notes`, in order, on `instrument` at
/// `rate`, the organ's unit of value counted anew at each of `sections`,
/// each placement's gain times `track_gain`, none sounding past
/// `ends` where the track ends there; its `clip` 0, the caller finding
/// its index when it gathers the clips. A note that sounds no sample has
/// no placement.
pub(crate) fn plan(
    instrument: &Instrument,
    notes: &[MelodyEvent],
    sections: &[Micros],
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> Vec<Placed> {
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
        Instrument::Organ(o) => pipes(o, notes, sections, track_gain, rate, ends),
        _ => notes
            .iter()
            .enumerate()
            .map(|(k, _)| {
                let (clip, placement) = one_by_one(instrument, notes, k, track_gain, rate, ends);
                // Its key let go at its written end, not where it rings on
                // into the next note.
                let up = notes[k].rings.unwrap_or(Micros(0)).max(notes[k].end());
                let written = sample_at(up, rate).saturating_sub(placement.at);
                let written = usize::try_from(written).unwrap_or(usize::MAX);
                let let_go = LetGo {
                    key: notes[k].key,
                    held: placement.count.min(written),
                };
                Placed {
                    clip,
                    then: None,
                    placement,
                    let_go: Some(let_go),
                }
            })
            .collect(),
    };
    placed.retain(|p| p.placement.count > 0);
    placed
}

/// A melody sung by `voice`, each of its legato lines one clip, sung from
/// its first note's seed as the voice's runs sing it, placed whole: it
/// fades itself out. A note of another gain than the one before is reached
/// as its pitch is, in the same glide. [`Error::InvalidLength`] at a line's
/// first note where the line is longer than the longest run. A line that
/// sounds no sample has no placement.
pub(crate) fn sung(
    voice: &Voice,
    notes: &[MelodyEvent],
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
            key: None,
        }));
        end = note.end();
    }
    let mut notes = notes;
    let mut placed = Vec::new();
    for line in voice::lines(voice, &steps) {
        let (own, rest) = notes.split_at(line.notes);
        notes = rest;
        let length = run_length(&line.run);
        if length > MAX_RUN {
            return Err(Error::InvalidLength {
                length,
                at: Some(own[0].at),
            });
        }
        let clip = Clip::new(Sound::Run(line.run.seed(own[0].seed)), rate);
        if clip.samples() == 0 {
            continue;
        }
        let glides = own
            .windows(2)
            .filter(|pair| pair[1].gain != pair[0].gain)
            .map(|pair| {
                let reached = pair[1].start.0 - line.start.0 + voice::GLIDE_REACHED.0;
                Glide {
                    at: samples_for(Micros(reached - voice::GLIDE.0), rate),
                    over: samples_for(voice::GLIDE, rate) as usize,
                    to: pair[1].gain,
                }
            })
            .collect();
        placed.push(Placed {
            placement: Placement {
                clip: 0,
                at: sample_at(line.start, rate),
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
            let_go: None,
        });
    }
    Ok(placed)
}

/// How late the note at `k` of `notes` starts on `kind`, by its weight: on
/// time where it is all the melody, no rest before it.
fn late(kind: InstrumentKind, notes: &[MelodyEvent], k: usize) -> Micros {
    let note = &notes[k];
    match note.weight {
        Some(weight) if accent::by_time(kind) && (notes.len() > 1 || note.start > Micros(0)) => {
            accent::delay(weight, note.length)
        }
        _ => Micros(0),
    }
}

/// A melody of the organ by the rules of its runs (`organ::run::plan`),
/// its downbeats late, its weak beats held short where articulated:
/// each pitch, written key and seed one clip, rendered as long as the runs
/// render it (1.5 s, a longer one in whole seconds, as long as its longest
/// note sounds up to `ends`); each note placed as the runs place it,
/// cut where it stops and faded out there over the time a pipe speaks on
/// (`RINGS_ON` of `organ::run`).
fn pipes(
    organ: &Organ,
    notes: &[MelodyEvent],
    sections: &[Micros],
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> Vec<Placed> {
    let line: Vec<organ::run::OrganNote> = notes
        .iter()
        .enumerate()
        .map(|(k, note)| organ::run::OrganNote {
            pressed: organ::run::Pressed {
                hz: note.hz,
                key: organ::key_of(note.hz, Some(note.key)),
            },
            seed: note.seed as i64,
            start: note.start,
            length: note.length,
            late: late(InstrumentKind::Organ, notes, k),
            held: note
                .weight
                .filter(|&weight| weight < 0.5)
                .map(|weight| accent::hold(weight, note.length)),
        })
        .collect();
    let end = notes.last().map_or(Micros(0), MelodyEvent::end);
    let until = ends.map_or(Micros(i64::MAX), |(_, ends)| ends);
    let planned = organ::run::plan(&line, sections, end, until, organ.touch, rate);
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
                let_go: None,
            }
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
    let stops = note.rings.map_or(stops, |rings| rings.max(stops));
    let (start, stops) = match note.weight {
        Some(weight) if accent::by_time(kind) => (
            Micros(note.start.0 + late(kind, notes, k).0),
            accent::stops(weight, note.start, note.length, stops),
        ),
        _ => (note.start, stops),
    };
    let last = notes.last().map_or(end, MelodyEvent::end);
    let last = ends.map_or(last, |(_, ends)| last.min(ends));
    let held = Micros(stops.0.min(last.0).max(start.0) - start.0);
    let at = sample_at(start, rate);
    let capped = held.0.saturating_add(coda(kind).0) > MAX_NOTE.0;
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
    let player = match note.emphasis {
        Some(emphasis) => Instrument::Piano(Piano::default().emphasis(emphasis)),
        None => instrument.clone(),
    };
    let sound = Note::new(player, note.hz, render_length(kind, held)).seed(note.seed);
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
/// attack are rendered as long as its runs render them. Nothing sounds
/// past `ends`.
#[allow(clippy::too_many_arguments)]
fn winds(
    instrument: &Instrument,
    articulation: &Articulation,
    attack_at: impl Fn(f64) -> Micros,
    notes: &[MelodyEvent],
    track_gain: f64,
    rate: u32,
    ends: Option<(u64, Micros)>,
) -> Vec<Placed> {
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
    let end = notes
        .iter()
        .map(MelodyEvent::end)
        .max()
        .unwrap_or(Micros(0));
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
                let_go: None,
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
            let_go: None,
        });
    }
    placed
}
