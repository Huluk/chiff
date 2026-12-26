//! Ornaments: the notes a player adds to one of a melody or of a left hand.
//!
//! How short those of Irish music are follows published measurements of flute
//! recordings (`doc/planner.md`).

use crate::instrument::InstrumentKind;
use crate::plan::accent;
use crate::plan::harmony::CHORD_SPREAD;
use crate::plan::rules::{as_timed, key_of};
use crate::plan::track::{Event, Lead, Pitch, Style, Track, TrackNote};
use crate::time::Micros;

/// Notes played in the place of one ([`play_ornaments`]), of the note
/// itself, the one above it and the one below it in the scale given, or in the
/// key of the track as heard.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ornament {
    /// The note above and the note in turn, starting above, for up to half
    /// the note's length, then the note held. On a short note the note, the
    /// one above and the note.
    Trill,
    /// The note, the one below and the note.
    Mordent,
    /// The one above, the note, the one below and the note.
    Turn,
    /// A very short note above, then the note, as Irish players part and
    /// stress notes. After that very note above, the short one is the next
    /// higher, so that it is not the same note struck twice.
    Cut,
    /// A very short note below, then the note.
    Strike,
    /// The note, a cut, the note, a strike and the note, all three as long.
    /// On a shorter note it starts with the cut, on a very short one it is a
    /// cut alone.
    Roll,
}

/// How long the short note of a cut or a strike is, and one of a trill, a
/// mordent or a turn; and each at least on a voice, which glides to it.
const GRACE: Micros = Micros(45_000);
const SHAKE: Micros = Micros(70_000);
const SUNG: Micros = Micros(90_000);

/// How long each is on the harp where the note is long enough: the finger
/// that plucked one comes back to stop it, which takes time.
const PLUCKED: Micros = Micros(100_000);

/// How much longer than what the planner takes for a chord they are at least.
const APART: i64 = 5_000;

/// The most times a trill goes up and back.
const MOST_SHAKES: i64 = 6;

/// How much softer the notes added are than the note, in dB, but for the
/// first of a trill and of a turn. A guess; on the harp they are as loud, as
/// harpists play them.
const ADDED_DB: f64 = -3.0;

/// `track` with `ornaments` played, each on the event at its place in
/// [`Track::events`]: to call after [`crate::improvise::expression()`], which
/// would take the short notes for the melody's, and before
/// [`crate::improvise::Rubato::apply`], of a rubato made up before.
///
/// The notes of an ornament fill the time of the note, starting with it.
/// They have its hand, phone and emphasis, and its gain, 3 dB less for those
/// added but on the harp. The last of them stays in the note's place in the events, the
/// others follow after all events. On the harp those added
/// are longer, up to 100 ms where the note leaves room. A given lead ([`Lead::Given`]) with the
/// note leads over all of them.
///
/// The notes above and below are the next of `scale`, which says of each pitch
/// class, from C to B, whether it belongs to the key; without one, or with
/// one of no notes, they are a semitone or a tone away, whichever is
/// heard more in the track, so they fit any mode. Pass a part in another key
/// as a track of its own.
///
/// Left as it is: an event that is not a note, a place there is none at, a
/// note too short (under 135 ms for a cut, a strike and a roll, 210 ms for a
/// trill and a mordent, 350 ms for a turn; longer on a voice and in a slow
/// harmony) or with a start before 0, and a track of another style than a
/// melody or a harmony. Of two ornaments on one event, the first is played.
pub fn play_ornaments(
    track: Track,
    ornaments: &[(usize, Ornament)],
    scale: Option<[bool; 12]>,
) -> Track {
    let mut track = track;
    let Some(speed) = Speed::of(&track) else {
        return track;
    };
    let neighbours = match scale {
        Some(scale) if scale.contains(&true) => Neighbours::Scale(scale),
        _ => Neighbours::Heard(heard(&track)),
    };
    let by_time = accent::by_time(track.instrument.kind());
    let added = match track.instrument.kind() {
        InstrumentKind::Harp => 0.0,
        _ => ADDED_DB,
    };
    let mut done = vec![false; track.events.len()];
    for &(at, ornament) in ornaments {
        let Some(Event::Note(note)) = track.events.get(at) else {
            continue;
        };
        if done[at] || note.start.0 < 0 {
            continue;
        }
        let Some(parts) = parts(ornament, note.length, speed) else {
            continue;
        };
        done[at] = true;
        let note = note.clone();
        let mut higher = neighbours.above(note.pitch);
        let cut = matches!(ornament, Ornament::Cut | Ornament::Roll);
        if cut && parts[0].step == Step::Above && sounds_before(&track, note.start, higher) {
            higher = neighbours.above(higher);
        }
        let pitches = [neighbours.below(note.pitch), note.pitch, higher];
        let mut played = Vec::with_capacity(parts.len());
        let mut start = note.start;
        for (i, part) in parts.iter().enumerate() {
            let mut next = TrackNote {
                pitch: match part.step {
                    Step::Below => pitches[0],
                    Step::Note => pitches[1],
                    Step::Above => pitches[2],
                },
                start,
                length: part.length,
                ..note.clone()
            };
            if part.soft {
                next.gain_db += added;
            }
            if i > 0 {
                next.join = crate::sound::Join::Auto;
                // One note starts late on a downbeat, not each.
                if by_time {
                    next.weight = note.weight.map(|weight| weight.min(0.9));
                }
            }
            start = Micros(start.0.saturating_add(part.length.0));
            played.push(next);
        }
        if let Style::Harmony(Lead::Given(lead)) = &mut track.style {
            let spread = as_timed(CHORD_SPREAD, track.tempo_factor).0;
            let leads = lead.iter().any(|&(at, pitch)| {
                key_of(pitch) == key_of(note.pitch) && (at.0 - note.start.0).abs() < spread
            });
            if leads {
                lead.extend(played.iter().skip(1).map(|n| (n.start, n.pitch)));
                lead.push((note.start, played[0].pitch));
            }
        }
        if let Some(last) = played.pop() {
            track.events[at] = Event::Note(last);
        }
        track.events.extend(played.into_iter().map(Event::Note));
    }
    track
}

/// Whether [`play_ornaments`] plays `ornament` on the event of `track` at the
/// place `at` in [`Track::events`]: a note, in a style that takes ornaments,
/// long enough for it.
#[cfg(any(feature = "arrange", test))]
pub(crate) fn fits_ornament(track: &Track, at: usize, ornament: Ornament) -> bool {
    let (Some(speed), Some(Event::Note(note))) = (Speed::of(track), track.events.get(at)) else {
        return false;
    };
    note.start.0 >= 0 && parts(ornament, note.length, speed).is_some()
}

/// How long the short notes are on a track.
#[derive(Clone, Copy)]
struct Speed {
    /// At least.
    grace: i64,
    shake: i64,
    /// At most, where it is more.
    most: i64,
}

impl Speed {
    /// Of a melody or a harmony whose tempo factor the planner takes.
    fn of(track: &Track) -> Option<Speed> {
        let least = match track.style {
            Style::Melody => 0,
            Style::Harmony(_) if track.tempo_factor.is_finite() && track.tempo_factor > 0.0 => {
                as_timed(CHORD_SPREAD, track.tempo_factor)
                    .0
                    .saturating_add(APART)
            }
            _ => return None,
        };
        let sung = match track.instrument.kind() {
            InstrumentKind::Voice => SUNG.0,
            _ => 0,
        };
        Some(Speed {
            grace: GRACE.0.max(least).max(sung),
            shake: SHAKE.0.max(least).max(sung),
            most: match track.instrument.kind() {
                InstrumentKind::Harp => PLUCKED.0,
                _ => 0,
            },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Below,
    Note,
    Above,
}

/// A note of an ornament.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part {
    step: Step,
    length: Micros,
    /// Whether it is softer than the note.
    soft: bool,
}

/// The notes of `ornament` on a note `length` long; none where it is too
/// short.
fn parts(ornament: Ornament, length: Micros, speed: Speed) -> Option<Vec<Part>> {
    let lasts = length.0;
    let long = |times: i64, unit: i64| lasts >= unit.saturating_mul(times);
    // As long as leaves the note its share, between the least and the most.
    let share = |least: i64, times: i64| least.max(speed.most.min(lasts / times));
    let (grace, shake) = match ornament {
        Ornament::Roll if long(9, speed.grace) => (share(speed.grace, 9), speed.shake),
        Ornament::Roll if long(6, speed.grace) => (share(speed.grace, 6), speed.shake),
        Ornament::Trill | Ornament::Turn if long(5, speed.shake) => {
            (speed.grace, share(speed.shake, 5))
        }
        _ => (share(speed.grace, 3), share(speed.shake, 3)),
    };
    let part = |step, length, soft| Part {
        step,
        length: Micros(length),
        soft,
    };
    let mut parts = match ornament {
        Ornament::Trill if long(5, shake) => {
            let shakes = (lasts / 2 / (2 * shake)).clamp(2, MOST_SHAKES);
            let mut parts = Vec::new();
            for i in 0..shakes {
                parts.push(part(Step::Above, shake, i > 0));
                parts.push(part(Step::Note, shake, true));
            }
            parts.pop();
            parts
        }
        Ornament::Trill if long(3, shake) => vec![
            part(Step::Note, shake, false),
            part(Step::Above, shake, true),
        ],
        Ornament::Mordent if long(3, shake) => vec![
            part(Step::Note, shake, false),
            part(Step::Below, shake, true),
        ],
        Ornament::Turn if long(5, shake) => vec![
            part(Step::Above, shake, false),
            part(Step::Note, shake, true),
            part(Step::Below, shake, true),
        ],
        Ornament::Roll if long(9, grace) => {
            let third = lasts / 3;
            vec![
                part(Step::Note, third, false),
                part(Step::Above, grace, true),
                part(Step::Note, third - grace, false),
                part(Step::Below, grace, true),
            ]
        }
        Ornament::Roll if long(6, grace) => vec![
            part(Step::Above, grace, true),
            part(Step::Note, lasts / 2 - grace, false),
            part(Step::Below, grace, true),
        ],
        Ornament::Cut | Ornament::Roll if long(3, grace) => vec![part(Step::Above, grace, true)],
        Ornament::Strike if long(3, grace) => vec![part(Step::Below, grace, true)],
        _ => return None,
    };
    let before: i64 = parts.iter().map(|part| part.length.0).sum();
    parts.push(part(Step::Note, lasts - before, false));
    Some(parts)
}

/// Whether a note of `pitch` in `track` sounds up to `start`, or stops so
/// shortly before that it would be heard struck twice.
fn sounds_before(track: &Track, start: Micros, pitch: Pitch) -> bool {
    track.events.iter().any(|event| match event {
        Event::Note(note) => {
            let end = note.start.0.saturating_add(note.length.0);
            key_of(note.pitch) == key_of(pitch)
                && note.start < start
                && end.saturating_add(JUST_BEFORE.0) >= start.0
        }
        _ => false,
    })
}

/// How long the end of a note is still just before the next.
const JUST_BEFORE: Micros = Micros(100_000);

/// How long each pitch class sounds in `track`, in µs.
fn heard(track: &Track) -> [f64; 12] {
    let mut heard = [0.0; 12];
    let mut add = |pitch: Pitch, length: Micros| {
        heard[usize::from(key_of(pitch) % 12)] += length.0.max(0) as f64;
    };
    for event in &track.events {
        match event {
            Event::Note(note) => add(note.pitch, note.length),
            Event::Chord(chord) => chord.pitches.iter().for_each(|&p| add(p, chord.length)),
            Event::Hit(_) => {}
        }
    }
    heard
}

/// How well a pitch class goes with what is `heard`: by its own time and, for
/// one the tune leaves out, by its fifths'.
fn fits(key: u8, heard: &[f64; 12]) -> f64 {
    let class = usize::from(key % 12);
    heard[class] + 0.01 * (heard[(class + 5) % 12] + heard[(class + 7) % 12])
}

/// What tells the notes above and below another.
enum Neighbours {
    /// The pitch classes of a scale, at least one.
    Scale([bool; 12]),
    /// How long each pitch class sounds in the track.
    Heard([f64; 12]),
}

impl Neighbours {
    /// The note above: the next of the scale, or as heard, a tone where
    /// neither suits better.
    fn above(&self, pitch: Pitch) -> Pitch {
        let key = key_of(pitch);
        match self {
            Neighbours::Scale(scale) => {
                let next = (key.saturating_add(1)..=127).find(|&key| belongs(key, scale));
                next.map_or(pitch, |key| moved(pitch, key))
            }
            Neighbours::Heard(_) if key > 125 => pitch,
            Neighbours::Heard(heard) => {
                let near = fits(key + 1, heard) > fits(key + 2, heard);
                moved(pitch, if near { key + 1 } else { key + 2 })
            }
        }
    }

    /// The note below: the next of the scale, or as heard, a semitone where
    /// neither suits better.
    fn below(&self, pitch: Pitch) -> Pitch {
        let key = key_of(pitch);
        match self {
            Neighbours::Scale(scale) => {
                let next = (0..key).rev().find(|&key| belongs(key, scale));
                next.map_or(pitch, |key| moved(pitch, key))
            }
            Neighbours::Heard(_) if key < 2 => pitch,
            Neighbours::Heard(heard) => {
                let far = fits(key - 2, heard) > fits(key - 1, heard);
                moved(pitch, if far { key - 2 } else { key - 1 })
            }
        }
    }
}

fn belongs(key: u8, scale: &[bool; 12]) -> bool {
    scale[usize::from(key % 12)]
}

fn moved(pitch: Pitch, key: u8) -> Pitch {
    match pitch {
        Pitch::Key(_) => Pitch::Key(key),
        Pitch::Exact { cents, .. } => Pitch::Exact { key, cents },
    }
}

#[cfg(test)]
mod tests {
    use super::{play_ornaments as play_in, *};
    use crate::Session;
    use crate::instrument::{Harp, HarpKind, Harpsichord, Instrument, Piano};
    use crate::plan::track::NoteEnd;

    fn above(pitch: Pitch, heard: &[f64; 12]) -> Pitch {
        Neighbours::Heard(*heard).above(pitch)
    }

    fn below(pitch: Pitch, heard: &[f64; 12]) -> Pitch {
        Neighbours::Heard(*heard).below(pitch)
    }

    /// In no given scale.
    fn play_ornaments(track: Track, ornaments: &[(usize, Ornament)]) -> Track {
        play_in(track, ornaments, None)
    }

    /// Notes of `keys` (0: a rest) and lengths in eighths of `eighth` µs.
    fn melody(instrument: Instrument, eighth: i64, notes: &[(u8, i64)]) -> Track {
        let mut at = 0;
        let mut events = Vec::new();
        for &(key, eighths) in notes {
            if key > 0 {
                let (start, length) = (Micros(at * eighth), Micros(eighths * eighth));
                events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
            }
            at += eighths;
        }
        Track::new(instrument, Style::Melody, events)
    }

    /// Its short notes have one length.
    fn piano() -> Instrument {
        Instrument::Piano(Piano::default())
    }

    fn harp() -> Instrument {
        Instrument::Harp(Harp::default().kind(HarpKind::Folk))
    }

    /// Key, start and length in ms of the notes, by start.
    fn notes(track: &Track) -> Vec<(u8, i64, i64)> {
        let mut notes: Vec<_> = track
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Note(n) => Some((key_of(n.pitch), n.start.0 / 1000, n.length.0 / 1000)),
                _ => None,
            })
            .collect();
        notes.sort_by_key(|n| n.1);
        notes
    }

    #[test]
    fn plays_each_ornament() {
        // C major, so that E has F above it and D below, B below C.
        let scale: Vec<_> = [60, 62, 64, 65, 67, 69, 71, 72].map(|key| (key, 1)).into();
        let on = |at: usize, ornament, ms: i64| {
            let track = melody(piano(), ms * 1000, &scale);
            let played = play_ornaments(track, &[(at, ornament)]);
            let from = ms * at as i64;
            let within = notes(&played)
                .into_iter()
                .filter(|n| (from..from + ms).contains(&n.1));
            within.map(|n| (n.0, n.1 - from, n.2)).collect::<Vec<_>>()
        };
        assert_eq!(on(2, Ornament::Cut, 200), [(65, 0, 45), (64, 45, 155)]);
        assert_eq!(on(2, Ornament::Strike, 200), [(62, 0, 45), (64, 45, 155)]);
        assert_eq!(
            on(0, Ornament::Mordent, 300),
            [(60, 0, 70), (59, 70, 70), (60, 140, 160)]
        );
        assert_eq!(
            on(2, Ornament::Turn, 400),
            [(65, 0, 70), (64, 70, 70), (62, 140, 70), (64, 210, 190)]
        );
        assert_eq!(
            on(2, Ornament::Trill, 300),
            [(64, 0, 70), (65, 70, 70), (64, 140, 160)]
        );
        // Half the note, then held.
        let long = on(2, Ornament::Trill, 1000);
        assert_eq!(
            long.iter().map(|n| n.0).collect::<Vec<_>>(),
            [65, 64, 65, 64, 65, 64]
        );
        assert_eq!(long[5], (64, 350, 650));
        assert_eq!(
            on(2, Ornament::Roll, 600),
            [
                (64, 0, 200),
                (65, 200, 45),
                (64, 245, 155),
                (62, 400, 45),
                (64, 445, 155)
            ]
        );
        assert_eq!(
            on(2, Ornament::Roll, 300),
            [(65, 0, 45), (64, 45, 105), (62, 150, 45), (64, 195, 105)]
        );
        assert_eq!(on(2, Ornament::Roll, 200), on(2, Ornament::Cut, 200));
        // Too short.
        for ornament in [
            Ornament::Trill,
            Ornament::Mordent,
            Ornament::Turn,
            Ornament::Cut,
        ] {
            assert_eq!(on(2, ornament, 100), [(64, 0, 100)]);
        }
    }

    /// Stepping down, a cut is not the note before struck again.
    #[test]
    fn cuts_above_the_note_before() {
        // F E as in Greensleeves, in A minor.
        let tune = [
            (69, 2),
            (72, 2),
            (74, 2),
            (67, 2),
            (77, 1),
            (76, 2),
            (74, 2),
        ];
        let track = melody(harp(), 150_000, &tune);
        for ornament in [Ornament::Cut, Ornament::Roll] {
            let played = notes(&play_ornaments(track.clone(), &[(5, ornament)]));
            assert_eq!(played[4], (77, 1200, 150));
            assert_eq!((played[5].0, played[5].1, played[6].0), (79, 1350, 76));
        }
        // Not after a rest.
        let rested = [(77, 1), (0, 1), (76, 2)];
        let track = melody(harp(), 150_000, &rested);
        let played = notes(&play_ornaments(track, &[(1, Ornament::Cut)]));
        assert_eq!(played[1].0, 77);
    }

    /// On the harp the short notes are longer where there is room.
    #[test]
    fn plucks_the_short_notes_of_the_harp() {
        let session = Session::new(48_000).unwrap();
        // When each pluck starts and how long it sounds before it is let go,
        // in ms.
        let held = |instrument: Instrument, ms: i64, ornament, end| {
            let track = melody(instrument, ms * 1000, &[(64, 1)]).note_end(end);
            let plan = session.plan(&play_ornaments(track, &[(0, ornament)]));
            let plan = plan.unwrap();
            let plucks = plan.placements().iter().filter(|p| !p.release);
            plucks
                .map(|p| (p.at / 48, p.count / 48))
                .collect::<Vec<_>>()
        };
        let (release, fade) = (NoteEnd::Release, NoteEnd::Fade);
        let cut = Ornament::Cut;
        // Each is let go as the next speaks.
        assert_eq!(held(harp(), 600, cut, release), [(0, 117), (100, 517)]);
        assert_eq!(held(harp(), 180, cut, release), [(0, 77), (60, 137)]);
        assert_eq!(held(harp(), 135, cut, release), [(0, 62), (45, 107)]);
        assert_eq!(held(piano(), 600, cut, release), [(0, 45), (45, 555)]);
        // 60 ms more, as every note that fades.
        assert_eq!(held(harp(), 600, cut, fade), [(0, 160), (100, 500)]);
        let trill = held(harp(), 1000, Ornament::Trill, release);
        assert_eq!(trill[..3], [(0, 117), (100, 117), (200, 117)]);
        // As loud as the note, elsewhere softer.
        for (instrument, softer) in [(harp(), 0.0), (piano(), 3.0)] {
            let track = melody(instrument, 600_000, &[(64, 1)]);
            let Event::Note(short) = play_ornaments(track, &[(0, cut)]).events.pop().unwrap()
            else {
                panic!("not a note");
            };
            assert_eq!(short.gain_db, -softer);
        }
    }

    /// The event keeps its place and its fields, the notes added follow.
    #[test]
    fn keeps_the_events_and_what_they_say() {
        let mut track = melody(piano(), 200_000, &[(60, 2), (62, 2)]);
        let Event::Note(note) = &mut track.events[0] else {
            panic!()
        };
        (note.gain_db, note.weight, note.emphasis) = (2.0, Some(1.0), 0.5);
        let written = track.clone();
        // Places there are none at, and a second one on an event.
        let asked = [(0, Ornament::Cut), (9, Ornament::Cut), (0, Ornament::Roll)];
        let played = play_ornaments(track, &asked);
        assert_eq!(played.events.len(), 3);
        assert_eq!(played.events[1], written.events[1]);
        let (Event::Note(kept), Event::Note(cut)) = (&played.events[0], &played.events[2]) else {
            panic!()
        };
        assert_eq!((kept.start, kept.length), (Micros(45_000), Micros(355_000)));
        assert_eq!(
            (kept.gain_db, kept.weight, kept.emphasis),
            (2.0, Some(1.0), 0.5)
        );
        assert_eq!(
            (cut.gain_db, cut.weight, cut.emphasis),
            (-1.0, Some(1.0), 0.5)
        );
        // On the harpsichord one note alone comes late on a downbeat.
        let track = Track {
            instrument: Instrument::Harpsichord(Harpsichord::default()),
            ..written.clone()
        };
        let played = play_ornaments(track, &asked);
        let Event::Note(kept) = &played.events[0] else {
            panic!()
        };
        assert_eq!(kept.weight, Some(0.9));
    }

    /// A tune of five notes gets the two of its key it leaves out.
    #[test]
    fn finds_the_notes_of_the_key() {
        let heard = |keys: &[u8]| {
            let notes: Vec<_> = keys.iter().map(|&key| (key, 1)).collect();
            heard(&melody(harp(), 1, &notes))
        };
        let five = heard(&[60, 62, 64, 67, 69]);
        assert_eq!(above(Pitch::Key(64), &five), Pitch::Key(65));
        assert_eq!(below(Pitch::Key(60), &five), Pitch::Key(59));
        let dorian = heard(&[62, 64, 65, 67, 69, 71, 72]);
        assert_eq!(above(Pitch::Key(69), &dorian), Pitch::Key(71));
        assert_eq!(below(Pitch::Key(62), &dorian), Pitch::Key(60));
        let exact = Pitch::Exact {
            key: 64,
            cents: 3.0,
        };
        assert_eq!(
            above(exact, &dorian),
            Pitch::Exact {
                key: 65,
                cents: 3.0
            }
        );
        for key in [0, 1, 126, 127] {
            let _ = (above(Pitch::Key(key), &five), below(Pitch::Key(key), &five));
        }
    }

    /// A given lead leads over the notes of its ornaments, too.
    #[test]
    fn leads_over_the_ornaments_of_a_lead() {
        let mut track = melody(piano(), 400_000, &[(64, 1), (62, 1)]);
        track.style = Style::Harmony(Lead::Given(vec![(Micros(0), Pitch::Key(64))]));
        let played = play_ornaments(track, &[(0, Ornament::Cut), (1, Ornament::Cut)]);
        let Style::Harmony(Lead::Given(lead)) = &played.style else {
            panic!()
        };
        assert_eq!(lead.len(), 3);
        assert_eq!(lead[1], (Micros(45_000), Pitch::Key(64)));
        assert!(matches!(lead[2], (Micros(0), Pitch::Key(65 | 66))));
    }

    /// The notes above and below are the next of the scale given, whatever is
    /// heard, over a gap too; a scale of no notes is none.
    #[test]
    fn plays_in_the_scale_given() {
        let scale: Vec<_> = [60, 62, 64, 65, 67, 69, 71, 72].map(|key| (key, 1)).into();
        let track = melody(piano(), 400_000, &scale);
        let classes = |classes: &[usize]| {
            let mut scale = [false; 12];
            classes.iter().for_each(|&class| scale[class] = true);
            Some(scale)
        };
        let turn = |at: usize, scale| {
            let played = play_in(track.clone(), &[(at, Ornament::Turn)], scale);
            let from = 400 * at as i64;
            let within = notes(&played)
                .into_iter()
                .filter(|n| (from..from + 400).contains(&n.1));
            within.map(|n| n.0).collect::<Vec<_>>()
        };
        assert_eq!(turn(4, None), [69, 67, 65, 67]);
        assert_eq!(turn(4, Some([false; 12])), turn(4, None));
        // G in C minor, and of the pentatonic scale D E G A B.
        assert_eq!(turn(4, classes(&[0, 2, 3, 5, 7, 8, 10])), [68, 67, 65, 67]);
        assert_eq!(turn(4, classes(&[2, 4, 7, 9, 11])), [69, 67, 64, 67]);
        // F sharp's own neighbours, itself not of the scale.
        assert_eq!(turn(3, classes(&[4, 6])), [66, 65, 64, 65]);
        // At the ends of the keys there is none beyond.
        let ends = melody(piano(), 400_000, &[(0, 1), (127, 1), (1, 1)]);
        for at in 0..2 {
            let played = play_in(ends.clone(), &[(at, Ornament::Turn)], classes(&[7]));
            assert!(notes(&played).iter().all(|n| n.0 <= 127));
        }
        // A cut after its very note above takes the next of the scale.
        let falling = melody(piano(), 400_000, &[(69, 1), (67, 1)]);
        let played = play_in(falling, &[(1, Ornament::Cut)], classes(&[0, 7, 9]));
        assert!(notes(&played).iter().any(|n| n.0 == 72));
    }

    /// It is played exactly where it fits.
    #[test]
    fn tells_where_an_ornament_fits() {
        let mut tracks = Vec::new();
        for instrument in [piano(), harp()] {
            let lengths = [(60, 1), (62, 2), (64, 3), (65, 5), (67, 8), (69, 12)];
            let track = melody(instrument, 45_000, &lengths);
            let mut slow = track.clone();
            slow.style = Style::Harmony(Lead::Highest);
            slow.tempo_factor = 0.3;
            let mut single = track.clone();
            single.style = Style::Single;
            let mut early = track.clone();
            if let Event::Note(note) = &mut early.events[5] {
                note.start = Micros(-1);
            }
            tracks.extend([track, slow, single, early]);
        }
        let mut fitting = 0;
        for track in tracks {
            for ornament in [
                Ornament::Trill,
                Ornament::Mordent,
                Ornament::Turn,
                Ornament::Cut,
                Ornament::Strike,
                Ornament::Roll,
            ] {
                for at in 0..=track.events.len() {
                    let played = play_ornaments(track.clone(), &[(at, ornament)]);
                    let fits = fits_ornament(&track, at, ornament);
                    assert_eq!(fits, played != track, "{ornament:?} {at}");
                    fitting += usize::from(fits);
                }
            }
        }
        assert!(fitting > 30);
    }
}
