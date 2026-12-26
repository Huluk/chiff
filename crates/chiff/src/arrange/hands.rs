//! What the hands share: the notes and the bars they are written under, and
//! why one cannot be written.

use std::fmt;

use crate::plan::rules::key_of;
use crate::{Event, Hand, Micros, Track};

use crate::arrange::bars::Bars;
use crate::arrange::harmony::{Chord, Quality};

/// Why no hand, chords or key can be found for a track; `at` is a place among
/// its events.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandError {
    /// The hand is not written for the instrument.
    Instrument,
    /// The track is neither a melody nor a harmony, or has no lead where one is
    /// needed.
    Style,
    /// A note is of the lower hand already.
    LowerHand { at: usize },
    /// A hit, or a note or a chord whose times the planner refuses.
    Event { at: usize },
    /// The bars are not as [`Bars`] says, or too long to find chords or a key
    /// in: more than 100 000 quarter notes.
    Bars,
    /// The bars hold no note to guess a key from.
    NoNotes,
}

impl HandError {
    /// The event it names.
    pub fn event(self) -> Option<usize> {
        match self {
            HandError::LowerHand { at } | HandError::Event { at } => Some(at),
            _ => None,
        }
    }
}

impl fmt::Display for HandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandError::Instrument => f.write_str("not a hand of this instrument"),
            HandError::Style => f.write_str("neither a melody nor a harmony with a lead"),
            HandError::LowerHand { at } => write!(f, "event {at} is of the lower hand already"),
            HandError::Event { at } => {
                write!(f, "event {at} is a hit, starts before 0 or has no length")
            }
            HandError::Bars => f.write_str("bars out of order, too long or of no beats"),
            HandError::NoNotes => f.write_str("no note in the bars"),
        }
    }
}

impl std::error::Error for HandError {}

/// A note struck: when and to when, and its key.
#[derive(Clone, Copy)]
pub(crate) struct Strike {
    pub(crate) start: Micros,
    pub(crate) end: Micros,
    pub(crate) key: u8,
}

/// The notes of `event`, if the planner takes its times.
pub(crate) fn strikes_of(event: &Event) -> Option<Vec<Strike>> {
    let (start, length, pitches) = match event {
        Event::Note(note) => (note.start, note.length, core::slice::from_ref(&note.pitch)),
        Event::Chord(chord) => (chord.start, chord.length, &chord.pitches[..]),
        _ => return None,
    };
    if start.0 < 0 || length.0 <= 0 {
        return None;
    }
    let end = Micros(start.0.saturating_add(length.0));
    let strikes = pitches.iter().map(|&pitch| {
        let key = key_of(pitch);
        Strike { start, end, key }
    });
    Some(strikes.collect())
}

pub(crate) fn strikes(track: &Track) -> Result<Vec<Strike>, HandError> {
    let mut strikes = Vec::new();
    for (at, event) in track.events.iter().enumerate() {
        strikes.extend(strikes_of(event).ok_or(HandError::Event { at })?);
    }
    Ok(strikes)
}

/// The notes of `track`, none of which may be of the lower hand.
pub(crate) fn upper_strikes(track: &Track) -> Result<Vec<Strike>, HandError> {
    let is_lower = |event: &Event| matches!(event, Event::Note(n) if n.hand == Hand::Lower);
    match track.events.iter().position(is_lower) {
        Some(at) => Err(HandError::LowerHand { at }),
        None => strikes(track),
    }
}

/// Beats of a bar with one chord.
pub(crate) struct Span {
    pub(crate) start: Micros,
    pub(crate) end: Micros,
    /// Whether it starts a bar.
    pub(crate) first: bool,
    /// The beats it lasts.
    pub(crate) beats: u32,
    /// The lowest key of the melody in it.
    pub(crate) lowest: Option<u8>,
}

/// A bar, or half of one where a figure starts anew there.
pub(crate) struct Frame {
    pub(crate) start: Micros,
    pub(crate) end: Micros,
    /// Whether it starts a bar.
    pub(crate) first: bool,
    pub(crate) beats: u32,
}

impl Frame {
    fn at(&self, beat: u32) -> Micros {
        let lasts = i128::from(self.end.0 - self.start.0);
        Micros(self.start.0 + (lasts * i128::from(beat) / i128::from(self.beats)) as i64)
    }
}

/// The frames of `bars` from the first note of `melody` on that start before
/// its end, and that end.
pub(crate) fn frames(melody: &[Strike], bars: &Bars) -> (Vec<Frame>, Micros) {
    let mut frames = Vec::new();
    let first = melody.iter().map(|n| n.start).min();
    let last = melody.iter().map(|n| n.end).max();
    let (Some(first), Some(last)) = (first, last) else {
        return (frames, Micros(0));
    };
    for bar in bars.starts.windows(2) {
        let (start, end) = (bar[0], bar[1]);
        let middle = Micros(start.0 + (end.0 - start.0) / 2);
        // An upbeat has no chord of its own.
        if first >= middle || start >= last {
            continue;
        }
        let beats = u32::from(bars.beats);
        let mut frame = |start, end, first, beats| {
            frames.push(Frame {
                start,
                end,
                first,
                beats,
            });
        };
        if bars.halved() {
            frame(start, middle, true, beats / 2);
            if middle < last {
                frame(middle, end, false, beats / 2);
            }
        } else {
            frame(start, end, true, beats);
        }
    }
    (frames, last)
}

/// The spans of `bars` that `chords` last for under `melody`, and the chord of
/// each, its root's pitch class and its quality. A chord changes on a beat:
/// each beat has the one that sounds longest in it.
pub(crate) fn harmonized(
    melody: &[Strike],
    bars: &Bars,
    chords: &[(Micros, Chord)],
) -> (Vec<Span>, Vec<(u8, Quality)>) {
    let mut chords = chords.to_vec();
    chords.sort_by_key(|chord| chord.0);
    let (mut spans, mut found): (Vec<Span>, Vec<(u8, Quality)>) = Default::default();
    let Some(&(first, _)) = chords.first() else {
        return (spans, found);
    };
    let (frames, last) = frames(melody, bars);
    for frame in frames {
        let mut going_on = false;
        for beat in 0..frame.beats {
            let (start, end) = (frame.at(beat), frame.at(beat + 1).min(last));
            let ended = start >= last;
            if !ended && end <= first {
                continue;
            }
            let chord = longest_in(start, end, &chords);
            match spans.last_mut() {
                Some(span) if going_on && (ended || found.last() == Some(&chord)) => {
                    span.beats += 1;
                    span.end = span.end.max(end);
                }
                _ if ended => {}
                _ => {
                    spans.push(Span {
                        start,
                        end,
                        first: frame.first && beat == 0,
                        beats: 1,
                        lowest: None,
                    });
                    found.push(chord);
                    going_on = true;
                }
            }
        }
    }
    for span in &mut spans {
        let sounding = melody
            .iter()
            .filter(|n| n.start < span.end && n.end > span.start);
        span.lowest = sounding.map(|n| n.key).min();
    }
    (spans, found)
}

/// The one of `chords`, in order of their starts, that sounds longest from
/// `start` to `end`, the first of equals.
fn longest_in(start: Micros, end: Micros, chords: &[(Micros, Chord)]) -> (u8, Quality) {
    let ends = chords.iter().skip(1).map(|next| next.0).chain([end]);
    let mut longest = (0, chords[0].1);
    for (&(from, chord), to) in chords.iter().zip(ends) {
        let lasts = to.min(end).0 - from.max(start).0;
        if lasts > longest.0 {
            longest = (lasts, chord);
        }
    }
    let Chord { root, kind } = longest.1;
    (root % 12, kind.quality())
}
