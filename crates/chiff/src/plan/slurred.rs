//! Notes of a guitar slurred on one string, hammered on and pulled off: one clip,
//! as the string sounds on from one to the next.

use crate::error::Error;
use crate::instrument::guitar::attack_point;
use crate::instrument::{Instrument, PalmMute};
use crate::plan::clip::Clip;
use crate::plan::legato::{Legato, LegatoKind, Step, StepNote};
use crate::plan::melody::{LetGo, Placed};
use crate::plan::placement::{Glide, Placement, Skip};
use crate::renderer::MAX_RUN;
use crate::sound::Join;
use crate::time::{Micros, sample_at, samples_for};

/// The most time between the end of a note and the start of one slurred to it, and
/// the most the two overlap: a player's notes do not meet to the microsecond, and
/// the string or the breath sounds on in between.
pub(crate) const TOUCHING: Micros = Micros(15_000);

/// How long the level takes to that of a note slurred to, where it is another: as long
/// as the string takes to pass on to its pitch. Sooner or longer, the pitch before is
/// heard to swell first.
const REACHED: Micros = Micros(3_000);

/// A note as written, to find which it is slurred to.
pub(crate) struct Written {
    pub(crate) hz: f64,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    /// Its hand: the notes of another are not slurred to it.
    pub(crate) upper: bool,
}

/// For each of `notes`, in any order, the one it is slurred to, if any: of those
/// that end where it starts, of another pitch, the nearest in pitch. The place of
/// a note that is to be slurred and has none before it, or whose string would
/// sound longer than a line may.
pub(crate) fn befores(notes: &[Written]) -> Result<Vec<Option<usize>>, Unslurred> {
    let mut befores = vec![None; notes.len()];
    let mut taken = vec![false; notes.len()];
    // Where the string of each was plucked, as far as known.
    let mut plucked: Vec<usize> = (0..notes.len()).collect();
    let mut by_end: Vec<(i64, usize)> = notes
        .iter()
        .enumerate()
        .map(|(k, note)| (note.start.0.saturating_add(note.length.0), k))
        .collect();
    by_end.sort_unstable();
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&k| notes[k].start);
    for k in order {
        let note = &notes[k];
        if note.join != Join::Slur {
            continue;
        }
        let from = by_end.partition_point(|&(end, _)| end < note.start.0 - TOUCHING.0);
        let to = by_end.partition_point(|&(end, _)| end <= note.start.0 + TOUCHING.0);
        let far = |&b: &usize| (notes[b].hz / note.hz).ln().abs();
        let before = by_end[from..to]
            .iter()
            .map(|&(_, b)| b)
            .filter(|&b| {
                let before = &notes[b];
                !taken[b]
                    && before.start < note.start
                    && before.hz != note.hz
                    && before.upper == note.upper
            })
            .min_by(|a, b| far(a).total_cmp(&far(b)));
        let Some(before) = before else {
            return Err(Unslurred::Alone(k));
        };
        taken[before] = true;
        plucked[k] = plucked[before];
        let first = plucked[k];
        let lasts = note.start.0.saturating_add(note.length.0) - notes[first].start.0;
        if lasts > MAX_RUN.0 {
            return Err(Unslurred::Long(first, Micros(lasts)));
        }
        befores[k] = Some(before);
    }
    Ok(befores)
}

/// Why a note cannot be slurred: it has none before it; or, of the first of its
/// string, how long that would sound.
#[derive(Debug, PartialEq)]
pub(crate) enum Unslurred {
    Alone(usize),
    Long(usize, Micros),
}

impl Unslurred {
    /// As an error, the note at each place that of the track's event `at` it.
    pub(crate) fn error(self, unsupported: Error, at: impl Fn(usize) -> usize) -> Error {
        match self {
            Unslurred::Alone(_) => unsupported,
            Unslurred::Long(first, length) => Error::InvalidLength {
                length,
                at: Some(at(first)),
            },
        }
    }
}

/// A note of a string that sounds on, its level against the track's.
pub(crate) struct Slurred {
    pub(crate) hz: f64,
    pub(crate) start: Micros,
    pub(crate) emphasis: f64,
    pub(crate) level: f64,
}

/// How a string stops, its key and sample.
pub(crate) enum Ends {
    /// Let go there, its body ringing out.
    LetGo(u8, u64),
    /// Faded out up to there over so many samples.
    Faded(u8, u64, usize),
}

impl Ends {
    /// As its last note `alone` does.
    pub(crate) fn of(alone: &Placed, lets_go: bool) -> Ends {
        let p = &alone.placement;
        let let_go = alone.let_go.expect("a guitar's note is let go");
        if lets_go {
            Ends::LetGo(let_go.key, p.at + let_go.held as u64)
        } else {
            Ends::Faded(let_go.key, p.at.saturating_add(p.count as u64), p.fade_out)
        }
    }
}

/// `notes`, in order, on one string of `guitar` under `palm`, the first plucked at sample
/// `begins`, each other at its start, heard as much later as the pluck is.
#[allow(clippy::too_many_arguments)]
pub(crate) fn placed(
    guitar: &Instrument,
    palm: PalmMute,
    notes: &[Slurred],
    begins: u64,
    ends: Ends,
    seed: u64,
    gain: f64,
    rate: u32,
) -> Placed {
    let first = &notes[0];
    let (key, end) = match ends {
        Ends::LetGo(key, end) | Ends::Faded(key, end, _) => (key, end),
    };
    let held = end.saturating_sub(begins);
    // Up to where the last is let go, or longer, unheard.
    let whole = Micros((held as i64).saturating_mul(1_000_000) / i64::from(rate));
    let steps: Vec<Step> = notes
        .iter()
        .enumerate()
        .map(|(i, note)| {
            let length = match notes.get(i + 1) {
                Some(next) => next.start.0 - note.start.0,
                None => (whole.0 - (note.start.0 - first.start.0)).max(1),
            };
            let join = if i == 0 { Join::Auto } else { Join::Slur };
            Step::Note(StepNote {
                hz: note.hz,
                length: Micros(length),
                join,
                phone: None,
            })
        })
        .collect();
    let string = Legato {
        instrument: guitar.clone(),
        steps,
        seed,
        kind: LegatoKind::Slurred {
            emphases: notes.iter().map(|note| note.emphasis).collect(),
            palm,
        },
    };
    let clip = Clip::legato(string, rate);
    // The string goes over to a pitch as late as its pluck is heard.
    let late = match guitar {
        Instrument::Guitar(guitar) => attack_point(guitar, false, first.emphasis),
        _ => Micros(0),
    };
    let glides = notes
        .windows(2)
        .filter(|pair| pair[1].level != pair[0].level)
        .map(|pair| Glide {
            at: samples_for(Micros(pair[1].start.0 - first.start.0 + late.0), rate),
            over: sample_at(REACHED, rate) as usize,
            to: pair[1].level,
        })
        .collect();
    let held = usize::try_from(held).unwrap_or(usize::MAX);
    let (count, fade_out) = match ends {
        Ends::LetGo(..) => (clip.samples(), 0),
        Ends::Faded(.., fade) => (held.min(clip.samples()), fade.min(held)),
    };
    Placed {
        placement: Placement {
            clip: 0,
            at: begins,
            skip: Skip::At(0),
            count,
            gain,
            level: first.level,
            glides,
            fade_out,
            goes_on: None,
            release: false,
        },
        clip,
        then: None,
        let_go: Some(LetGo { key, held }),
    }
}

/// The note plucked where others are slurred to it.
pub(crate) struct First {
    pub(crate) hz: f64,
    pub(crate) length: Micros,
    pub(crate) emphasis: f64,
    pub(crate) seed: u64,
}

/// Notes slurred on a string, each with its emphasis, under `palm`.
pub(crate) struct Strung<'a> {
    pub(crate) steps: &'a [Step],
    pub(crate) emphases: &'a [f64],
    pub(crate) palm: PalmMute,
    pub(crate) seed: u64,
}

/// The notes of `clip`, slurred on a string; none of another.
pub(crate) fn string_of(clip: &Clip) -> Option<Strung<'_>> {
    let string = clip.as_legato()?;
    let LegatoKind::Slurred { emphases, palm } = &string.kind else {
        return None;
    };
    Some(Strung {
        steps: &string.steps,
        emphases,
        palm: *palm,
        seed: string.seed,
    })
}

/// The first note of `clip`, one of notes slurred on a string; none of another.
pub(crate) fn first_of(clip: &Clip) -> Option<First> {
    let Strung {
        steps,
        emphases,
        seed,
        ..
    } = string_of(clip)?;
    let (Some(Step::Note(first)), Some(&emphasis)) = (steps.first(), emphases.first()) else {
        return None;
    };
    Some(First {
        hz: first.hz,
        length: first.length,
        emphasis,
        seed,
    })
}
