//! What an organist's right hand plays under a melody: a second voice, one that
//! moves on under long notes or is held over into the next chord, or two notes
//! of the chord.
//!
//! The notes for a whole tune are searched together, as in `right_hand.rs`. How
//! much each choice pays is by judgement.

use std::collections::BTreeSet;

use crate::arrange::bars::Bars;
use crate::arrange::error::HandError;
use crate::arrange::hands::{Span, harmonized, upper_strikes};
use crate::arrange::harmony::{Harmony, Key, Quality};
use crate::arrange::right_hand::likeliest;
use crate::arrange::style::RightFigure;
use crate::arrange::{inner_voice, suspensions};
use crate::improvise::melody::lead_line;
use crate::plan::harmony::level_under_lead;
use crate::{Event, InstrumentKind, Lead, Micros, Pitch, Style, Track, TrackNote};

/// The lowest key added, G3: the left hand and the pedal play below.
pub(super) const LOWEST: u8 = 55;

/// Below B3 a second voice leaves the left hand little room for three voices.
pub(super) const LOW: (u8, f64) = (59, 1.5);

/// The level of a second voice and of each of two notes, in dB under the melody.
const VOICE_DB: f64 = -4.0;
const CHORD_DB: f64 = -6.0;

/// How well a second voice lies 3 to 12 semitones under the melody.
pub(super) const APART: [f64; 10] = [2.0, 2.0, 0.2, -0.5, 0.0, 1.6, 1.6, -1.0, -2.0, -0.8];

/// A time between two strikes, in which the melody does not go below `over`.
pub(super) struct Slot {
    pub(super) start: Micros,
    pub(super) end: Micros,
    pub(super) over: u8,
    pub(super) chord: (u8, Quality),
    /// Whether it is on a beat, starts a chord, and starts with a note of the
    /// melody.
    pub(super) on_beat: bool,
    pub(super) changes: bool,
    pub(super) sung: bool,
    /// Whether it follows the slot before without a rest.
    pub(super) follows: bool,
    /// How long a beat lasts.
    pub(super) beat: i64,
    /// Whether the beat has three parts.
    pub(super) by_thirds: bool,
}

/// `track` with the notes of
/// [`right_hand_in()`](crate::arrange::right_hand_in()).
pub(super) fn add(
    mut track: Track,
    bars: &Bars,
    figure: RightFigure,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    let added = made_up(&track, bars, figure, harmony)?;
    if added.is_empty() {
        return Ok(track);
    }
    if track.style == Style::Melody {
        track.style = Style::Harmony(Lead::Highest);
    }
    track.events.extend(added.into_iter().map(Event::Note));
    Ok(track)
}

fn made_up(
    track: &Track,
    bars: &Bars,
    figure: RightFigure,
    harmony: &Harmony,
) -> Result<Vec<TrackNote>, HandError> {
    if track.instrument.kind() != InstrumentKind::Organ {
        return Err(HandError::Instrument);
    }
    if !bars.are_valid() {
        return Err(HandError::Bars);
    }
    let struck = upper_strikes(track)?;
    lead_line(track).ok_or(HandError::Style)?;
    let (spans, chords) = harmonized(&struck, bars, &harmony.chords);
    let slots = || slots(&struck, &spans, &chords, bars.division, figure);
    let played = match figure {
        RightFigure::Chords => {
            let slots = slots();
            let pairs = pairs(&slots, harmony.key);
            let voice = |voice: usize| {
                let line = pairs.iter().map(|pair| pair.get(voice).copied()).collect();
                held(&slots, line)
            };
            [voice(0), voice(1)].concat()
        }
        RightFigure::SecondVoice => {
            let slots = slots();
            held(&slots, line(&slots, harmony.key))
        }
        RightFigure::InnerVoice => {
            inner_voice::play(&struck, &spans, &chords, bars.division, harmony.key)
        }
        RightFigure::Suspensions => suspensions::play(&slots(), harmony.key),
    };
    let level = if figure == RightFigure::Chords {
        CHORD_DB
    } else {
        VOICE_DB
    };
    let notes = played.iter().map(|&(start, end, key)| {
        // What the planner takes off a note under others that start with it.
        let with = struck.iter().filter(|n| n.start.0 == start).map(|n| n.key);
        let with: BTreeSet<u8> = with
            .chain(played.iter().filter(|n| n.0 == start).map(|n| n.2))
            .collect();
        let planned = match with.last() {
            Some(&top) if top != key => 20.0 * level_under_lead(with.len()).log10(),
            _ => 0.0,
        };
        TrackNote::new(Pitch::Key(key), Micros(start), Micros(end - start)).gain_db(level - planned)
    });
    Ok(notes.collect())
}

/// The notes of `line`, a key for each of `slots`, each its start, its end and its
/// key; the same key again is held on.
fn held(slots: &[Slot], line: Vec<Option<u8>>) -> Vec<(i64, i64, u8)> {
    let mut held: Vec<(i64, i64, u8)> = Vec::new();
    for (slot, key) in slots.iter().zip(line) {
        let Some(key) = key else { continue };
        match held.last_mut() {
            Some(last) if last.2 == key && slot.follows && last.1 == slot.start.0 => {
                last.1 = slot.end.0;
            }
            _ => held.push((slot.start.0, slot.end.0, key)),
        }
    }
    held
}

/// The times the added voices may be struck.
fn slots(
    struck: &[crate::arrange::hands::Strike],
    spans: &[Span],
    chords: &[(u8, Quality)],
    division: u8,
    figure: RightFigure,
) -> Vec<Slot> {
    let mut slots: Vec<Slot> = Vec::new();
    for (span, &chord) in spans.iter().zip(chords) {
        let beat = (span.end.0 - span.start.0) / i64::from(span.beats);
        let near = |at: i64| {
            let off = (at - span.start.0).rem_euclid(beat);
            off.min(beat - off) * 16 <= beat
        };
        let mut starts: BTreeSet<i64> = struck
            .iter()
            .map(|n| n.start.0)
            .filter(|at| (span.start.0..span.end.0).contains(at))
            .collect();
        if figure == RightFigure::Chords {
            starts.retain(|&at| near(at));
        }
        starts.insert(span.start.0);
        let starts: Vec<i64> = starts.into_iter().collect();
        for (i, &start) in starts.iter().enumerate() {
            let next = starts.get(i + 1).copied().unwrap_or(span.end.0);
            let sounding = |n: &&crate::arrange::hands::Strike| n.start.0 < next && n.end.0 > start;
            let over = struck.iter().filter(sounding).map(|n| n.key).min();
            let begins = struck.iter().any(|n| n.start.0 <= start && n.end.0 > start);
            let last = struck.iter().filter(sounding).map(|n| n.end.0).max();
            let (Some(over), true, Some(last)) = (over, begins, last) else {
                continue;
            };
            slots.push(Slot {
                start: Micros(start),
                end: Micros(next.min(last)),
                over,
                chord,
                on_beat: near(start),
                changes: start == span.start.0,
                sung: struck.iter().any(|n| n.start.0 == start),
                follows: slots.last().is_some_and(|before| before.end.0 == start),
                beat,
                by_thirds: division.is_multiple_of(3),
            });
        }
    }
    slots
}

pub(super) fn has(key: u8, (root, quality): (u8, Quality)) -> bool {
    quality.contains(&((key + 12 - root) % 12))
}

/// What `key` pays for not being of the key, or of the other seventh of minor.
pub(super) fn foreign(key: u8, chord: (u8, Quality), tonality: Key) -> f64 {
    let class = key % 12;
    if has(key, chord) {
        return 0.0;
    }
    if !tonality.allows(class) {
        return -5.0;
    }
    let leading = (tonality.tonic % 12 + 11) % 12;
    let minor = tonality.scale()[usize::from((leading + 11) % 12)];
    if minor && class == leading {
        -2.0
    } else if minor && (class + 1) % 12 == leading && has(leading, chord) {
        -5.0
    } else {
        0.0
    }
}

/// A second voice under `slots`.
fn line(slots: &[Slot], tonality: Key) -> Vec<Option<u8>> {
    let ways = |i: usize| {
        let slot: &Slot = &slots[i];
        let mut ways = vec![(None, -12.0)];
        for (far, apart) in (3u8..).zip(APART) {
            if slot.over < LOWEST + far {
                continue;
            }
            let key = slot.over - far;
            let mut likely = apart + foreign(key, slot.chord, tonality);
            if !has(key, slot.chord) {
                likely -= match (slot.changes, slot.on_beat) {
                    (true, _) => 4.0,
                    (_, true) => 3.0,
                    _ => 0.8,
                };
            }
            if key < LOW.0 {
                likely -= LOW.1;
            }
            ways.push((Some(key), likely));
        }
        ways
    };
    likeliest(slots.len(), ways, |i, from, to| {
        let (Some(from), Some(to)) = (*from, *to) else {
            return 0.0;
        };
        if slots[i].follows {
            leads(&slots[i - 1], from, &slots[i], to)
        } else {
            0.0
        }
    })
}

/// How well a voice goes from the key `from` in `before` to `to` in `slot`.
pub(super) fn leads(before: &Slot, from: u8, slot: &Slot, to: u8) -> f64 {
    let apart = to.abs_diff(from);
    let mut likely = -0.15 * f64::from(apart);
    if apart > 5 {
        likely -= 1.5;
    }
    // Notes out of the chord come and go by step.
    if apart > 2 && !(has(from, before.chord) && has(to, slot.chord)) {
        likely -= 2.5;
    }
    // Nor does it keep a fifth or an octave from the tune.
    let (was, is) = (before.over - from, slot.over - to);
    if was == is && matches!(is, 7 | 12) && apart != 0 {
        likely -= 3.0;
    }
    likely
}

/// Two notes of the chord under each of `slots`, the lower first.
fn pairs(slots: &[Slot], tonality: Key) -> Vec<Vec<u8>> {
    likeliest(
        slots.len(),
        |i| {
            let slot = &slots[i];
            let lowest = LOWEST.max(slot.over.saturating_sub(12));
            let keys: Vec<u8> = (lowest..slot.over.saturating_sub(2))
                .filter(|&key| has(key, slot.chord))
                .collect();
            let third = |key: u8| (key + 12 - slot.chord.0) % 12 == slot.chord.1[1];
            let mut ways = vec![(Vec::new(), -12.0)];
            for &low in &keys {
                let far = slot.over - low;
                ways.push((vec![low], -5.0 - 0.1 * f64::from(far.abs_diff(7))));
                for &up in keys.iter().filter(|&&up| up >= low + 3) {
                    let thirds = [low, up, slot.over].into_iter().filter(|&key| third(key));
                    let mut likely = match thirds.count() {
                        0 => -2.5,
                        1 => 0.0,
                        _ => -1.0,
                    };
                    // Close under the melody.
                    likely -= 0.15 * f64::from(far.abs_diff(8));
                    likely += foreign(up, slot.chord, tonality);
                    ways.push((vec![low, up], likely));
                }
            }
            ways
        },
        |i, from, to| {
            if !slots[i].follows || from.len() != 2 || to.len() != 2 {
                return 0.0;
            }
            let mut likely = 0.0;
            for (&from, &to) in from.iter().zip(to) {
                likely -= 0.25 * f64::from(from.abs_diff(to));
                if from == to {
                    likely += 0.8;
                }
                let (was, is) = (slots[i - 1].over - from, slots[i].over - to);
                if was == is && matches!(is, 7 | 12) && from != to {
                    likely -= 1.5;
                }
            }
            likely
        },
    )
}
