//! Which hand of a pianist plays each note, from the notes alone.
//!
//! The most comfortable way to play them is searched: chord by chord, the
//! lowest notes to the lower hand and the others to the upper, a hand
//! paying for each jump, each stretch, each note out of its register and
//! each it plays while it holds another.
//! The costs are fitted to the two staves of the piano parts of the
//! OpenScore Lieder Corpus (see `CREDITS.md`).

use crate::plan::harmony::CHORD_SPREAD;
use crate::plan::rules::{as_timed, key_of};
use crate::plan::track::{Event, Hand, Style, Track, TrackChord, TrackNote};
use crate::time::Micros;

/// What a hand pays for each semitone its middle moves, over the root of
/// the seconds since it last played and [`READY`].
const MOVE: f64 = 0.11;
const READY: f64 = 0.22;

/// After this many seconds a hand gets no readier.
const READIEST: f64 = 2.0;

/// The semitones a hand spans at ease, notes it still holds included, and
/// what it pays for each beyond.
const AT_EASE: f64 = 11.4;
const STRETCH: f64 = 5.0;

/// The key between the registers of the hands, and what a hand pays for each
/// semitone of a note beyond it.
const MIDDLE: f64 = 59.0;
const BEYOND: f64 = 0.41;

/// What a hand pays for leaving a chord to the other.
const IDLE: f64 = 2.9;

/// What a hand pays for a chord while it still holds a note.
const BUSY: f64 = 2.9;

/// How many of the best ways so far are followed up.
const WAYS: usize = 12;

/// The most notes of a chord a hand takes over half of them.
const UNEVEN: usize = 5;

/// `track` with each note of a [`Style::Harmony`] given to the hand that
/// would play it on a keyboard ([`TrackNote::hand`]): to call before
/// [`crate::improvise::expression()`] and [`crate::Part::track`] on a track
/// that does not say, as they level each hand apart.
///
/// The hands are guessed from the keys and the times: a hand jumps and
/// stretches as little as it can and stays in its register. On piano parts
/// of songs it was not fitted to, 91 notes of 100 are given to the staff
/// they are written on. The same notes give the same hands.
///
/// A chord event with notes for the lower hand becomes its notes, at its
/// place in the events; they sound as the chord does but for their hand. All
/// else stays as it is.
///
/// A track comes back as it is in another style, where a note is already
/// of [`Hand::Lower`], where no two notes sound together (one line needs one
/// hand), and where its times or its tempo factor are refused.
pub fn split_hands(track: Track) -> Track {
    match lower_notes(&track) {
        Some(lower) if lower.contains(&true) => with_lower(track, &lower),
        _ => track,
    }
}

/// A note struck: when and to when, and its key.
#[derive(Clone, Copy)]
struct Strike {
    start: Micros,
    end: Micros,
    key: u8,
}

/// The notes of `event`, if none is of the lower hand and the planner takes
/// its times.
fn strikes_of(event: &Event) -> Option<Vec<Strike>> {
    let (start, length, pitches) = match event {
        Event::Note(note) if note.hand == Hand::Lower => return None,
        Event::Note(note) => (note.start, note.length, core::slice::from_ref(&note.pitch)),
        Event::Chord(chord) => (chord.start, chord.length, &chord.pitches[..]),
        Event::Hit(_) => return None,
    };
    if start.0 < 0 || length.0 <= 0 {
        return None;
    }
    let end = Micros(start.0.saturating_add(length.0));
    let strike = |&pitch| Strike {
        start,
        end,
        key: key_of(pitch),
    };
    Some(pitches.iter().map(strike).collect())
}

/// Whether the lower hand plays each note of `track`, a chord's one after
/// another; none where its hands are not to be found.
fn lower_notes(track: &Track) -> Option<Vec<bool>> {
    let factor = track.tempo_factor;
    if !matches!(track.style, Style::Harmony(_)) || !factor.is_finite() || factor <= 0.0 {
        return None;
    }
    let mut strikes = Vec::new();
    for event in &track.events {
        strikes.extend(strikes_of(event)?);
    }
    let spread = as_timed(CHORD_SPREAD, factor);
    let mut order: Vec<usize> = (0..strikes.len()).collect();
    order.sort_by_key(|&i| strikes[i].start);
    if is_a_line(&strikes, &order, spread) {
        return None;
    }
    let mut lower = vec![false; strikes.len()];
    for i in search(&strikes, order, spread) {
        lower[i] = true;
    }
    Some(lower)
}

/// Whether no two of `strikes`, in `order`, sound together for longer than
/// `spread`, as notes played legato may.
fn is_a_line(strikes: &[Strike], order: &[usize], spread: Micros) -> bool {
    let mut end = Micros(0);
    order.iter().all(|&i| {
        let Strike { start, end: up, .. } = strikes[i];
        let alone = end.0.saturating_sub(start.0) <= spread.0;
        end = end.max(up);
        alone
    })
}

/// Where a hand is: the middle of its last chord, when that was struck, and
/// the lowest and the highest key it holds, up to when.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    middle: f64,
    struck: Micros,
    lowest: f64,
    highest: f64,
    holds: Micros,
}

impl Place {
    fn rest(middle: f64) -> Place {
        Place {
            middle,
            struck: Micros(0),
            lowest: middle,
            highest: middle,
            holds: Micros(0),
        }
    }

    /// The hand after it plays `notes`, low to high, at `at`, and what it
    /// pays for that; `beyond` is how far a key is out of its register.
    fn play(
        self,
        notes: &[Strike],
        at: Micros,
        spread: Micros,
        beyond: impl Fn(f64) -> f64,
    ) -> (Place, f64) {
        let (Some(first), Some(last)) = (notes.first(), notes.last()) else {
            return (self, IDLE);
        };
        let (low, high) = (f64::from(first.key), f64::from(last.key));
        let middle = (low + high) / 2.0;
        let rested = ((at.0 - self.struck.0) as f64 / 1e6).min(READIEST);
        let mut cost = MOVE * (middle - self.middle).abs() / (READY + rested).sqrt();
        cost += notes
            .iter()
            .map(|n| BEYOND * beyond(f64::from(n.key)).max(0.0))
            .sum::<f64>();
        let mut place = Place {
            middle,
            struck: at,
            lowest: low,
            highest: high,
            holds: notes.iter().map(|n| n.end).fold(at, Micros::max),
        };
        if self.holds.0.saturating_sub(at.0) > spread.0 {
            cost += BUSY;
            place.lowest = place.lowest.min(self.lowest);
            place.highest = place.highest.max(self.highest);
            place.holds = place.holds.max(self.holds);
        }
        cost += STRETCH * (place.highest - place.lowest - AT_EASE).max(0.0);
        (place, cost)
    }
}

/// A way to play the chords so far: where the lower and the upper hand are,
/// what they paid, the way it goes on from and how many notes of its last
/// chord the lower hand took.
#[derive(Clone, Copy)]
struct Way {
    hands: (Place, Place),
    cost: f64,
    from: usize,
    lower: usize,
}

/// The notes of `strikes`, struck in `order`, that the lower hand plays:
/// chord by chord (notes within `spread` of its first) the best few
/// ways to divide them so far are kept.
fn search(strikes: &[Strike], mut order: Vec<usize>, spread: Micros) -> Vec<usize> {
    let mut ways = vec![Way {
        hands: (Place::rest(MIDDLE - 12.0), Place::rest(MIDDLE + 12.0)),
        cost: 0.0,
        from: 0,
        lower: 0,
    }];
    // Each chord's first note and one past its last in `order`, and the
    // ways kept after it.
    let mut chords: Vec<(usize, usize, Vec<Way>)> = Vec::new();
    let mut from = 0;
    while from < order.len() {
        let at = strikes[order[from]].start;
        let size = order[from..]
            .iter()
            .take_while(|&&i| strikes[i].start.0 - at.0 <= spread.0)
            .count();
        let to = from + size;
        order[from..to].sort_by(|&a, &b| strikes[a].key.cmp(&strikes[b].key));
        let chord: Vec<Strike> = order[from..to].iter().map(|&i| strikes[i]).collect();
        let divisions = if size > 2 * UNEVEN {
            size / 2 - UNEVEN..=size / 2 + UNEVEN
        } else {
            0..=size
        };
        let mut next = Vec::with_capacity(ways.len() * (size + 1));
        for (i, way) in ways.iter().enumerate() {
            for lower in divisions.clone() {
                let (low, high) = chord.split_at(lower);
                let (left, a) = way.hands.0.play(low, at, spread, |key| key - MIDDLE);
                let (right, b) = way.hands.1.play(high, at, spread, |key| MIDDLE - key);
                next.push(Way {
                    hands: (left, right),
                    cost: way.cost + a + b,
                    from: i,
                    lower,
                });
            }
        }
        next.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let mut best: Vec<Way> = Vec::with_capacity(WAYS);
        for way in next {
            if best.len() == WAYS {
                break;
            }
            if best.iter().all(|kept| kept.hands != way.hands) {
                best.push(way);
            }
        }
        chords.push((from, to, core::mem::replace(&mut ways, best)));
        from = to;
    }
    let mut lower = Vec::new();
    let mut way = ways[0];
    for (from, _, before) in chords.iter().rev() {
        lower.extend_from_slice(&order[*from..from + way.lower]);
        way = before[way.from];
    }
    lower
}

/// `track` with its notes of the lower hand as `lower` says, a chord's one
/// after another.
fn with_lower(track: Track, lower: &[bool]) -> Track {
    let mut lower = lower.iter().copied();
    let mut events = Vec::with_capacity(track.events.len());
    for event in track.events {
        match event {
            Event::Note(note) => {
                let hand = hand_of(lower.next());
                events.push(Event::Note(TrackNote { hand, ..note }));
            }
            Event::Chord(chord) => {
                let hands: Vec<Hand> = chord
                    .pitches
                    .iter()
                    .map(|_| hand_of(lower.next()))
                    .collect();
                if hands.contains(&Hand::Lower) && is_its_notes(&chord) {
                    events.extend(notes_of(&chord, &hands));
                } else {
                    events.push(Event::Chord(chord));
                }
            }
            hit @ Event::Hit(_) => events.push(hit),
        }
    }
    Track { events, ..track }
}

fn hand_of(lower: Option<bool>) -> Hand {
    if lower == Some(true) {
        Hand::Lower
    } else {
        Hand::Upper
    }
}

/// Whether the planner takes `chord` in a harmony, where it is its notes;
/// what it refuses is left for it to refuse.
fn is_its_notes(chord: &TrackChord) -> bool {
    let plain = TrackChord::new(Vec::new(), chord.start, chord.length);
    chord.accent.is_none()
        && chord.direction == plain.direction
        && chord.spread == plain.spread
        && (chord.emphasis.is_empty() || chord.emphasis.len() == chord.pitches.len())
}

fn notes_of(chord: &TrackChord, hands: &[Hand]) -> Vec<Event> {
    let notes = chord.pitches.iter().zip(hands).enumerate();
    notes
        .map(|(i, (&pitch, &hand))| {
            Event::Note(TrackNote {
                gain_db: chord.gain_db,
                weight: chord.weight,
                hand,
                emphasis: chord.emphasis.get(i).copied().unwrap_or(0.0),
                palm_mute: chord.palm_mute,
                swell: chord.swell,
                ..TrackNote::new(pitch, chord.start, chord.length)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Accent, Instrument, Lead, Piano, Pitch, Session};

    fn ms(ms: i64) -> Micros {
        Micros(ms * 1000)
    }

    fn note(key: u8, start: i64, length: i64) -> TrackNote {
        TrackNote::new(Pitch::Key(key), ms(start), ms(length))
    }

    fn harmony(events: Vec<Event>) -> Track {
        let piano = Instrument::Piano(Piano::default());
        Track::new(piano, Style::Harmony(Lead::Highest), events)
    }

    fn of(notes: &[(u8, i64, i64)]) -> Track {
        let notes = notes
            .iter()
            .map(|&(key, start, length)| note(key, start, length));
        harmony(notes.map(Event::Note).collect())
    }

    /// The keys of the lower hand, in the order of the events.
    fn lower(track: &Track) -> Vec<u8> {
        let notes = track.events.iter().filter_map(|event| match event {
            Event::Note(note) if note.hand == Hand::Lower => Some(key_of(note.pitch)),
            _ => None,
        });
        notes.collect()
    }

    /// The lower hand plays the broken chord up to a third under the melody,
    /// which the upper holds.
    #[test]
    fn finds_a_broken_chord_under_a_melody() {
        let melody = [
            (67, 0, 1000),
            (72, 1000, 500),
            (71, 1500, 500),
            (69, 2000, 1000),
        ];
        let keys = [48, 55, 52, 55, 48, 55, 52, 55, 53, 60, 57, 60];
        let broken = keys.into_iter().zip(0..);
        let mut notes = melody.to_vec();
        notes.extend(broken.map(|(key, i)| (key, i * 250, 250)));
        let track = of(&notes);
        let split = split_hands(track.clone());
        assert_eq!(lower(&split), keys);
        assert_eq!(split_hands(track.clone()), split);
        // The hands alone change, and are not found anew.
        assert_eq!(split_hands(split.clone()), split);
        let mut plain = split;
        for event in &mut plain.events {
            if let Event::Note(note) = event {
                note.hand = Hand::Upper;
            }
        }
        assert_eq!(plain, track);
    }

    /// Octaves deep and chords high, wherever they stand in the events.
    #[test]
    fn divides_what_one_hand_cannot_reach() {
        let track = of(&[
            (76, 500, 400),
            (36, 0, 500),
            (48, 0, 500),
            (72, 500, 400),
            (67, 500, 400),
            (64, 0, 500),
        ]);
        assert_eq!(lower(&split_hands(track)), [36, 48]);
    }

    /// A chord event for both hands becomes its notes, one for the upper
    /// alone stays; they sound as before but for the hands.
    #[test]
    fn takes_chords_apart() {
        let chord = |keys: &[u8], start| {
            let pitches: Vec<Pitch> = keys.iter().map(|&key| Pitch::Key(key)).collect();
            TrackChord::new(pitches, ms(start), ms(400))
                .gain_db(-2.0)
                .weight(0.5)
        };
        let both = Event::Chord(chord(&[40, 47, 71, 76], 0));
        let high = Event::Chord(chord(&[72, 76], 500));
        let split = split_hands(harmony(vec![both.clone(), high.clone()]));
        let hand = |key, hand| {
            let note = note(key, 0, 400).gain_db(-2.0).weight(0.5);
            Event::Note(note.hand(hand))
        };
        let apart = vec![
            hand(40, Hand::Lower),
            hand(47, Hand::Lower),
            hand(71, Hand::Upper),
            hand(76, Hand::Upper),
            high,
        ];
        assert_eq!(split.events, apart);
        let session = Session::new(48_000).unwrap();
        session.plan(&split).unwrap();
        // One the planner refuses stays for it to refuse.
        let accented = harmony(vec![Event::Chord(
            chord(&[40, 47, 71, 76], 0).accent(Accent::new(0, 1.0)),
        )]);
        assert_eq!(split_hands(accented.clone()), accented);
        assert!(session.plan(&accented).is_err());
    }

    #[test]
    fn leaves_what_has_no_hands_to_find() {
        let line = of(&[(48, 0, 500), (72, 500, 520), (50, 1000, 500)]);
        let two = of(&[(48, 0, 500), (72, 0, 500)]);
        let marked = harmony(vec![
            Event::Note(note(72, 0, 500).hand(Hand::Lower)),
            Event::Note(note(48, 0, 500)),
        ]);
        let early = of(&[(48, -1, 500), (72, 0, 500)]);
        let empty = of(&[]);
        let melody = Track {
            style: Style::Melody,
            ..two.clone()
        };
        let slow = two.clone().tempo_factor(0.0);
        for track in [line, marked, early, empty, melody, slow] {
            assert_eq!(split_hands(track.clone()), track);
        }
        assert_eq!(lower(&split_hands(two)), [48]);
        // At the ends of time.
        let end = i64::MAX;
        let last = [(48, 0), (72, 0), (48, end), (72, end)];
        let last =
            last.map(|(key, start)| TrackNote::new(Pitch::Key(key), Micros(start), Micros(end)));
        assert_eq!(
            lower(&split_hands(harmony(last.map(Event::Note).to_vec()))),
            [48, 48]
        );
    }
}
