//! The melody of a track, as what is made up around it hears it.

use std::collections::BTreeSet;

use crate::plan::harmony::CHORD_SPREAD;
use crate::plan::rules::{as_timed, key_of};
use crate::plan::track::{Event, Hand, Lead, Style, Track};
use crate::time::Micros;

/// The melody of `track` as the expression and the rubato hear it, the start
/// and the written key of each of its notes: the notes of a
/// [`Style::Melody`], the lead of a [`Style::Harmony`], of notes struck
/// together one.
///
/// None for a track of another style or without a lead, and for one whose
/// times the planner refuses.
#[cfg(feature = "arrange")]
pub(crate) fn lead_line(track: &Track) -> Option<BTreeSet<(Micros, u8)>> {
    Melody::of(track)?.led()
}

/// A note of a melody line: when it starts and is let go, its key and its metric
/// weight, if it has one.
#[derive(Clone, Copy)]
pub(super) struct LineNote {
    pub(super) start: Micros,
    pub(super) end: Micros,
    pub(super) key: u8,
    pub(super) weight: Option<f64>,
}

/// The sounds of a track, one for each event, and its melody among them.
pub(super) struct Melody {
    pub(super) sounds: Vec<Option<Sound>>,
    /// Whether a melody leads.
    pub(super) leads: bool,
    pub(super) line: Vec<LineNote>,
    /// The start and the key of each note of the line.
    pub(super) notes: BTreeSet<(Micros, u8)>,
}

impl Melody {
    /// Of a melody or a harmony; none of another style or of times the
    /// planner refuses.
    pub(super) fn of(track: &Track) -> Option<Melody> {
        let (leads, spread) = match &track.style {
            Style::Melody => (true, Micros(0)),
            Style::Harmony(lead) if track.tempo_factor.is_finite() && track.tempo_factor > 0.0 => (
                *lead != Lead::None,
                as_timed(CHORD_SPREAD, track.tempo_factor),
            ),
            _ => return None,
        };
        let sounds = track
            .events
            .iter()
            .map(sound)
            .collect::<Option<Vec<Option<Sound>>>>()?;
        let present: Vec<Sound> = sounds.iter().flatten().copied().collect();
        let line = top_line(&present, &track.style, spread);
        let notes = line.iter().map(|n| (n.start, n.key)).collect();
        Some(Melody {
            sounds,
            leads,
            line,
            notes,
        })
    }

    /// The start and the key of each note of the melody, if one leads.
    pub(super) fn led(self) -> Option<BTreeSet<(Micros, u8)>> {
        self.leads.then_some(self.notes)
    }
}

/// A note, or a chord as its highest, and the hand that plays it.
#[derive(Clone, Copy)]
pub(super) struct Sound {
    pub(super) note: LineNote,
    pub(super) hand: Hand,
}

/// What of `event` can be of a melody line, if anything; none at all where
/// the planner refuses its times.
pub(super) fn sound(event: &Event) -> Option<Option<Sound>> {
    let (start, length, key, hand, weight) = match event {
        Event::Note(note) => (
            note.start,
            note.length,
            Some(key_of(note.pitch)),
            note.hand,
            note.weight,
        ),
        Event::Chord(chord) => {
            let top = chord.pitches.iter().map(|&pitch| key_of(pitch)).max();
            (chord.start, chord.length, top, Hand::Upper, chord.weight)
        }
        Event::Hit(_) => return Some(None),
    };
    if start.0 < 0 || length.0 <= 0 {
        return None;
    }
    let end = Micros(start.0.saturating_add(length.0));
    Some(key.map(|key| Sound {
        note: LineNote {
            start,
            end,
            key,
            weight,
        },
        hand,
    }))
}

/// The line that shapes the phrases of `sounds` in `style`: of those
/// starting within `spread` one, the highest of the given line, else the
/// highest of the upper hand; of both hands where the upper plays none. In a
/// harmony a note under higher ones for as long as it lasts, as of a voice that
/// moves under a held note, is not of the line, unless it is given.
pub(super) fn top_line(sounds: &[Sound], style: &Style, spread: Micros) -> Vec<LineNote> {
    let upper = sounds.iter().any(|s| s.hand == Hand::Upper);
    let given = |note: &LineNote| match style {
        Style::Harmony(Lead::Given(line)) => line.iter().any(|&(at, pitch)| {
            key_of(pitch) == note.key && at.0.abs_diff(note.start.0) <= spread.0.unsigned_abs()
        }),
        _ => false,
    };
    let mut candidates: Vec<(bool, LineNote)> = sounds
        .iter()
        .map(|s| (given(&s.note), *s))
        .filter(|&(given, s)| given || !upper || s.hand == Hand::Upper || *style == Style::Melody)
        .map(|(given, s)| (given, s.note))
        .collect();
    candidates.sort_by_key(|(_, note)| note.start);
    if matches!(style, Style::Harmony(_)) {
        let is_under = under_others(&candidates);
        let mut is_under = is_under.into_iter();
        candidates.retain(|&(given, _)| !is_under.next().unwrap_or(false) || given);
    }
    let mut line: Vec<(bool, LineNote)> = Vec::new();
    let mut from = Micros(0);
    for (given, note) in candidates {
        match line.last_mut() {
            Some(top) if note.start.0 - from.0 <= spread.0 => {
                if (given, note.key) > (top.0, top.1.key) {
                    *top = (given, note);
                }
            }
            _ => {
                from = note.start;
                line.push((given, note));
            }
        }
    }
    line.into_iter().map(|(_, note)| note).collect()
}

/// Which of `notes`, in order of start, others are above from before they start until
/// they end.
fn under_others(notes: &[(bool, LineNote)]) -> Vec<bool> {
    // Those before that still sound.
    let mut sounding: Vec<LineNote> = Vec::new();
    let mut under = Vec::with_capacity(notes.len());
    for (i, (_, note)) in notes.iter().enumerate() {
        sounding.retain(|other| other.end > note.start);
        let above = sounding.iter().filter(|other| other.key > note.key);
        let mut until = above.map(|other| other.end).max().unwrap_or(note.start);
        if until > note.start {
            for (_, next) in &notes[i + 1..] {
                if until >= note.end || next.start > until {
                    break;
                }
                if next.key > note.key {
                    until = until.max(next.end);
                }
            }
        }
        under.push(until >= note.end);
        sounding.push(*note);
    }
    under
}
