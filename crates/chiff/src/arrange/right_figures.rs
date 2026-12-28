//! What a player's right hand adds under a melody as a voice of its own: a second
//! voice, one that runs on, or one that is held over into the next chord.
//!
//! The notes for a whole tune are searched together, as in `right_hand.rs`. How
//! much each choice pays stands in `tuning/right-hand`.

use std::collections::BTreeSet;

use crate::arrange::bars::Bars;
use crate::arrange::error::HandError;
use crate::arrange::hands::{Span, harmonized, upper_strikes};
use crate::arrange::harmony::{Harmony, Key, Quality};
use crate::arrange::right_hand::likeliest;
use crate::arrange::right_tables::{levels, second_voice as cost};
use crate::arrange::style::RightFigure;
use crate::arrange::{left_hand, lute_style, moving_voice, right_hand, suspensions};
use crate::improvise::melody::lead_line;
use crate::plan::harmony::level_under_lead;
use crate::{Event, InstrumentKind, Lead, Micros, Pitch, Style, Track, TrackNote};

/// The lowest key added, G3: the left hand and the pedal play below.
pub(super) const LOWEST: u8 = 55;

/// Times this near are one: bars and notes may be rounded apart.
pub(super) const NEAR: i64 = 1_000;

/// Below B3 an added voice leaves the left hand little room for three voices.
pub(super) const LOW: u8 = 59;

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
/// [`right_hand()`](crate::arrange::right_hand()).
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
    if !left_hand::is_for(track.instrument.kind()) {
        return Err(HandError::Instrument);
    }
    if !bars.are_valid() {
        return Err(HandError::Bars);
    }
    let struck = upper_strikes(track)?;
    lead_line(track).ok_or(HandError::Style)?;
    let (spans, chords) = harmonized(&struck, bars, &harmony.chords);
    let slots = || slots(&struck, &spans, &chords, bars.division);
    let played = match figure {
        RightFigure::Fuller { amount } => return right_hand::made_up(track, bars, amount, harmony),
        RightFigure::SecondVoice => {
            let slots = slots();
            held(&slots, line(&slots, harmony.key))
        }
        RightFigure::MovingVoice => {
            moving_voice::play(&struck, &spans, &chords, bars.division, harmony.key)
        }
        RightFigure::Suspensions => suspensions::play(&slots(), harmony.key),
        RightFigure::LuteStyle => {
            lute_style::play(&struck, &spans, &chords, bars.division, harmony.key)
        }
    };
    let played = snapped(played, &struck);
    let level = match (figure, track.instrument.kind()) {
        // A harpsichord has no softer touch, and one hand plays on one manual.
        (_, InstrumentKind::Harpsichord) | (RightFigure::MovingVoice, InstrumentKind::Organ) => {
            levels::EQUAL_DB
        }
        _ => levels::VOICE_DB,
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

/// `played` with the times that are nearly those of `struck` made the same.
fn snapped(
    played: Vec<(i64, i64, u8)>,
    struck: &[crate::arrange::hands::Strike],
) -> Vec<(i64, i64, u8)> {
    let to = |at: i64| {
        let mut times = struck.iter().flat_map(|n| [n.start.0, n.end.0]);
        times.find(|time| (time - at).abs() <= NEAR).unwrap_or(at)
    };
    let played = played
        .into_iter()
        .map(|(start, end, key)| (to(start), to(end), key));
    played.filter(|&(start, end, _)| start < end).collect()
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
            .filter(|at| (span.start.0 - NEAR..span.end.0 - NEAR).contains(at))
            .collect();
        if starts.first().is_none_or(|&at| at > span.start.0 + NEAR) {
            starts.insert(span.start.0);
        }
        let starts: Vec<i64> = starts.into_iter().collect();
        for (i, &start) in starts.iter().enumerate() {
            let next = starts.get(i + 1).copied().unwrap_or(span.end.0);
            let sounding = |n: &&crate::arrange::hands::Strike| {
                n.start.0 < next - NEAR && n.end.0 > start + NEAR
            };
            let over = struck.iter().filter(sounding).map(|n| n.key).min();
            let begins = struck
                .iter()
                .any(|n| n.start.0 <= start + NEAR && n.end.0 > start + NEAR);
            let last = struck.iter().filter(sounding).map(|n| n.end.0).max();
            let (Some(over), true, Some(last)) = (over, begins, last) else {
                continue;
            };
            if let Some(before) = slots.last_mut()
                && (before.end.0 - start).abs() <= NEAR
            {
                before.end = Micros(start);
            }
            slots.push(Slot {
                start: Micros(start),
                end: Micros(next.min(last)),
                over,
                chord,
                on_beat: near(start),
                changes: (start - span.start.0).abs() <= NEAR,
                sung: struck.iter().any(|n| (n.start.0 - start).abs() <= NEAR),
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
        let mut ways = vec![(None, cost::NONE)];
        for (far, apart) in (3u8..).zip(cost::APART) {
            if slot.over < LOWEST + far {
                continue;
            }
            let key = slot.over - far;
            let mut likely = apart + foreign(key, slot.chord, tonality);
            if !has(key, slot.chord) {
                likely += match (slot.changes, slot.on_beat) {
                    (true, _) => cost::OUT_AT_CHANGE,
                    (_, true) => cost::OUT_ON_BEAT,
                    _ => cost::OUT_OFF_BEAT,
                };
            }
            if key < LOW {
                likely += cost::LOW;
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
    let mut likely = cost::FAR * f64::from(apart);
    if apart > 5 {
        likely += cost::WIDE;
    }
    // Notes out of the chord come and go by step.
    if apart > 2 && !(has(from, before.chord) && has(to, slot.chord)) {
        likely += cost::LEAP_OUT;
    }
    // Nor does it keep a fifth or an octave from the tune.
    let (was, is) = (before.over - from, slot.over - to);
    if was == is && matches!(is, 7 | 12) && apart != 0 {
        likely += cost::PARALLEL;
    }
    likely
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::{Chord, ChordKind, Figure, Mode, left_hand, right_hand};
    use crate::arrange::{OrnamentStyle, ornaments, track_chords};
    use crate::{Flute, Harp, Harpsichord, Instrument, Organ, Ornament, Piano};

    const FIGURES: [RightFigure; 4] = [
        RightFigure::SecondVoice,
        RightFigure::MovingVoice,
        RightFigure::Suspensions,
        RightFigure::LuteStyle,
    ];

    const G: (u8, ChordKind) = (7, ChordKind::Major);
    const C: (u8, ChordKind) = (0, ChordKind::Major);
    const D7: (u8, ChordKind) = (2, ChordKind::Seventh);

    fn organ() -> Instrument {
        Instrument::Organ(Organ::default())
    }

    /// The second half of Großer Gott, wir loben dich, in G, a beat a second, and its
    /// chords by beat.
    fn hymn(instrument: Instrument) -> (Track, Bars, Harmony) {
        let notes = [
            (69, 2),
            (71, 1),
            (72, 1),
            (71, 1),
            (69, 1),
            (71, 2),
            (72, 1),
            (74, 3),
            (76, 2),
            (76, 1),
            (74, 1),
            (72, 1),
            (71, 1),
            (72, 1),
            (71, 1),
            (69, 1),
            (67, 3),
        ];
        let mut at = 0;
        let mut events = Vec::new();
        for (key, beats) in notes {
            let length = Micros(beats * 1_000_000);
            events.push(Event::Note(TrackNote::new(
                Pitch::Key(key),
                Micros(at),
                length,
            )));
            at += length.0;
        }
        let chords = [
            (0, D7),
            (2, G),
            (3, D7),
            (6, G),
            (12, C),
            (15, G),
            (18, D7),
            (21, G),
        ];
        let chords =
            chords.map(|(beat, (root, kind))| (Micros(beat * 1_000_000), Chord::new(root, kind)));
        let bars = Bars::new((0..9).map(|i| Micros(i * 3_000_000)).collect(), 3);
        let harmony = Harmony::new(Key::new(7, Mode::Major), chords.to_vec());
        (Track::new(instrument, Style::Melody, events), bars, harmony)
    }

    fn notes(events: &[Event]) -> Vec<TrackNote> {
        let note = |event: &Event| match event {
            Event::Note(note) => note.clone(),
            _ => unreachable!(),
        };
        events.iter().map(note).collect()
    }

    fn key(note: &TrackNote) -> u8 {
        match note.pitch {
            Pitch::Key(key) => key,
            _ => unreachable!(),
        }
    }

    fn end(note: &TrackNote) -> i64 {
        note.start.0 + note.length.0
    }

    /// The melody and the notes `figure` adds.
    fn played(instrument: Instrument, figure: RightFigure) -> (Vec<TrackNote>, Vec<TrackNote>) {
        let (track, bars, harmony) = hymn(instrument);
        let written = track.events.clone();
        let track = right_hand(track, &bars, figure, &harmony).unwrap();
        assert_eq!(track.style, Style::Harmony(Lead::Highest));
        let (melody, added) = track.events.split_at(written.len());
        assert_eq!(melody, written);
        (notes(melody), notes(added))
    }

    #[test]
    fn adds_one_voice_under_the_melody() {
        for instrument in [
            organ(),
            Instrument::Piano(Piano::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Harp(Harp::default()),
        ] {
            for figure in FIGURES {
                let (melody, added) = played(instrument.clone(), figure);
                assert!(!added.is_empty());
                for pair in added.windows(2) {
                    if figure == RightFigure::LuteStyle {
                        assert!(pair[0].start < pair[1].start, "{pair:?}");
                        continue;
                    }
                    assert!(end(&pair[0]) <= pair[1].start.0, "{figure:?}: two at once");
                }
                for note in &added {
                    assert!(key(note) >= LOWEST && note.hand == crate::Hand::Upper);
                    let over = melody
                        .iter()
                        .filter(|n| n.start.0 < end(note) && end(n) > note.start.0);
                    assert!(over.clone().count() > 0);
                    assert!(
                        over.clone().all(|n| key(n) > key(note)),
                        "{figure:?}: {note:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn goes_mostly_in_thirds_and_sixths() {
        let (melody, added) = played(organ(), RightFigure::SecondVoice);
        let sweet = melody.iter().filter(|over| {
            let under = added
                .iter()
                .find(|n| n.start <= over.start && end(n) > over.start.0);
            under.is_some_and(|n| matches!(key(over) - key(n), 3 | 4 | 8 | 9))
        });
        assert!(sweet.count() * 3 >= melody.len() * 2);
    }

    /// It runs in sixteenths under a slow beat, in eighths under a quick one, and rests
    /// under the last note.
    #[test]
    fn moves_on_under_the_melody() {
        let (melody, added) = played(organ(), RightFigure::MovingVoice);
        assert!(added.len() > 2 * melody.len(), "{}", added.len());
        let shortest = |notes: &[TrackNote]| notes.iter().map(|n| n.length.0).min();
        assert_eq!(shortest(&added), Some(250_000));
        assert!(added.last().unwrap().length.0 >= 3_000_000);
        let near = added
            .windows(2)
            .filter(|n| key(&n[0]).abs_diff(key(&n[1])) <= 2);
        assert!(near.count() * 3 > added.len() * 2);
        let (mut track, _, mut harmony) = hymn(organ());
        for event in &mut track.events {
            if let Event::Note(note) = event {
                note.start.0 /= 2;
                note.length.0 /= 2;
            }
        }
        for chord in &mut harmony.chords {
            chord.0.0 /= 2;
        }
        let bars = Bars::new((0..9).map(|i| Micros(i * 1_500_000)).collect(), 3);
        let written = track.events.len();
        let track = right_hand(track, &bars, RightFigure::MovingVoice, &harmony).unwrap();
        assert_eq!(shortest(&notes(&track.events[written..])), Some(250_000));
    }

    /// One note after another where the melody holds, with it only where a chord comes,
    /// of the chord, and at most two held under it, never none; the last chord is broken
    /// once.
    #[test]
    fn breaks_chords_where_the_melody_holds() {
        let (melody, added) = played(
            Instrument::Harpsichord(Harpsichord::default()),
            RightFigure::LuteStyle,
        );
        let (_, _, harmony) = hymn(organ());
        assert!(added.len() > melody.len(), "{}", added.len());
        for note in &added {
            let chord = harmony.chords.iter().rfind(|chord| chord.0 <= note.start);
            let (root, quality) = (chord.unwrap().1.root, chord.unwrap().1.kind);
            let above = (key(note) + 12 - root) % 12;
            assert!(matches!(above, 0 | 4 | 7) || quality == ChordKind::Seventh && above == 10);
            let held = added
                .iter()
                .filter(|n| n.start <= note.start && end(n) > note.start.0);
            assert!(held.count() <= 2);
            // As loud as the melody: more only where the planner takes it off again.
            let with_tune = melody.iter().any(|over| over.start == note.start);
            assert_eq!(note.gain_db > 0.0, with_tune);
        }
        let with_tune = |n: &&TrackNote| melody.iter().any(|over| over.start == n.start);
        assert!(added.iter().filter(with_tune).count() * 3 < added.len());
        for over in &melody {
            let under = |n: &TrackNote| n.start <= over.start && end(n) > over.start.0;
            assert!(added.iter().any(under), "{:?}", over.start);
        }
        let last = melody.last().unwrap();
        let after: Vec<_> = added.iter().filter(|n| n.start > last.start).collect();
        assert_eq!(after.len(), 2);
        assert!(after.iter().all(|n| end(n) == end(last)));
    }

    /// Bars a microsecond off the notes, as rounding gives them, change nothing.
    #[test]
    fn takes_times_rounded_apart_for_one() {
        for figure in FIGURES {
            let count = |off: i64| {
                let (track, mut bars, mut harmony) = hymn(organ());
                for bar in &mut bars.starts[1..] {
                    bar.0 += off;
                }
                for chord in &mut harmony.chords {
                    chord.0.0 += off;
                }
                let written = track.events.len();
                let track = right_hand(track, &bars, figure, &harmony).unwrap();
                let added = notes(&track.events[written..]);
                assert!(added.iter().all(|n| n.length.0 > 100_000), "{figure:?}");
                let gains = added.iter().map(|n| (key(n), (n.gain_db * 10.0) as i64));
                gains.collect::<Vec<_>>()
            };
            assert_eq!(count(1), count(0), "{figure:?}");
            assert_eq!(count(-1), count(0), "{figure:?}");
        }
    }

    /// By Stölzel's rules: held over from a consonance, a step down to a note of the
    /// chord, while the melody waits; and the tenor and the alto do not have that note
    /// before.
    #[test]
    fn resolves_what_it_holds_over() {
        let (track, bars, harmony) = hymn(organ());
        let written = track.events.len();
        let track = right_hand(track, &bars, RightFigure::Suspensions, &harmony).unwrap();
        let track = left_hand(track, &bars, Figure::Hymn, &harmony).unwrap();
        let all = notes(&track.events);
        let (melody, others) = all.split_at(written);
        let is_upper = |n: &&TrackNote| n.hand == crate::Hand::Upper;
        let (added, lower): (Vec<&TrackNote>, Vec<&TrackNote>) = others.iter().partition(is_upper);
        let mut count = 0;
        for (at, _) in &harmony.chords {
            let Some(i) = added.iter().position(|n| n.start < *at && end(n) > at.0) else {
                continue;
            };
            let chord = harmony
                .chords
                .iter()
                .find(|chord| chord.0 == *at)
                .unwrap()
                .1;
            let class = |key: u8| (key + 12 - chord.root) % 12;
            let kind: &[u8] = if chord.kind == ChordKind::Seventh {
                &[0, 4, 7, 10]
            } else {
                &[0, 4, 7]
            };
            if kind.contains(&class(key(added[i]))) {
                continue;
            }
            count += 1;
            let to = added[i + 1];
            assert_eq!(to.start.0, end(added[i]));
            assert!(matches!(key(added[i]) - key(to), 1 | 2));
            assert!(kind.contains(&class(key(to))));
            assert!(
                melody
                    .iter()
                    .any(|n| n.start.0 <= at.0 && end(n) > to.start.0)
            );
            let mut chord: Vec<u8> = lower
                .iter()
                .filter(|n| n.start <= *at && end(n) > at.0)
                .map(|n| key(n))
                .collect();
            chord.sort_unstable();
            assert_eq!(class(chord[0]), 0, "{chord:?}");
            assert!(
                chord[1..].iter().all(|k| k % 12 != key(to) % 12),
                "{chord:?}"
            );
        }
        assert!(count >= 3, "{count}");
    }

    /// On an organ a moving voice and the hymn under it are as loud as the melody, and
    /// the bass is louder; under a softer voice the hymn is softer, too.
    #[test]
    fn sings_as_loud_as_the_melody() {
        let lower = |instrument: Instrument, more: f64| {
            let (track, bars, harmony) = hymn(instrument);
            let mut track = right_hand(track, &bars, RightFigure::MovingVoice, &harmony).unwrap();
            for event in &mut track.events {
                if let Event::Note(note) = event {
                    note.gain_db += if note.gain_db == 0.0 { 0.0 } else { more };
                }
            }
            let track = left_hand(track, &bars, Figure::Hymn, &harmony).unwrap();
            let mut lower = notes(&track.events);
            lower.retain(|note| note.hand == crate::Hand::Lower);
            lower
        };
        let louder = |instrument: Instrument| {
            let pairs = lower(instrument.clone(), 0.0);
            let pairs = pairs.into_iter().zip(lower(instrument, -4.0));
            let mut by: Vec<i32> = pairs
                .map(|(loud, soft)| {
                    assert_eq!((&loud.pitch, loud.start), (&soft.pitch, soft.start));
                    ((loud.gain_db - soft.gain_db) * 10.0).round() as i32
                })
                .collect();
            by.sort_unstable();
            by.dedup();
            by
        };
        assert_eq!(louder(organ()), [80, 115]);
        assert_eq!(louder(Instrument::Harpsichord(Harpsichord::default())), [0]);
    }

    #[test]
    fn refuses_what_it_cannot_play() {
        let (track, bars, harmony) = hymn(Instrument::Flute(Flute::default()));
        let add = |track: Track, bars: &Bars| {
            right_hand(track, bars, RightFigure::SecondVoice, &harmony).map(|_| ())
        };
        assert_eq!(add(track, &bars), Err(HandError::Instrument));
        let (track, ..) = hymn(organ());
        assert_eq!(
            add(track.clone(), &Bars::new(vec![], 3)),
            Err(HandError::Bars)
        );
        let below = left_hand(track.clone(), &bars, Figure::Hymn, &harmony).unwrap();
        let at = track.events.len();
        assert_eq!(add(below, &bars), Err(HandError::LowerHand { at }));
        let single = Track {
            style: Style::Single,
            ..track
        };
        assert_eq!(add(single, &bars), Err(HandError::Style));
    }

    /// The voice that moves or resolves under a held note is not heard as the melody:
    /// the ornaments go on the tune, as many as without it, and the chords found stay.
    #[test]
    fn leaves_the_melody_to_the_tune() {
        let (plain, bars, harmony) = hymn(organ());
        for figure in FIGURES {
            let track = right_hand(plain.clone(), &bars, figure, &harmony).unwrap();
            assert_eq!(lead_line(&track), lead_line(&plain), "{figure:?}");
            let found = |track: &Track| track_chords(track, &bars, harmony.key).unwrap();
            assert_eq!(found(&track), found(&plain), "{figure:?}");
            let mut trills = 0;
            for seed in 0..20 {
                let signs = |track: &Track| {
                    let track = track.clone().seed(seed);
                    ornaments(&track, &bars, OrnamentStyle::Classical, 1.0, None)
                };
                assert_eq!(signs(&track), signs(&plain), "{figure:?}, seed {seed}");
                trills += signs(&track)
                    .iter()
                    .filter(|sign| sign.1 == Ornament::Trill)
                    .count();
            }
            assert!(trills > 0);
            // And they can be played there, on an instrument without data.
            let session = crate::Session::new(48_000).unwrap();
            let instrument = Instrument::Harpsichord(Harpsichord::default());
            let track = Track {
                instrument,
                ..track
            };
            let signs = ornaments(&track, &bars, OrnamentStyle::Classical, 1.0, None);
            let track = crate::play_ornaments(track, &signs, None);
            crate::Part::track(&session, &track).unwrap();
        }
    }
}
