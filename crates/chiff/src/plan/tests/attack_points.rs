//! When the written notes of a track are heard.

use super::*;
use crate::{Cello, HeardNote};

fn heard(track: &Track) -> Vec<HeardNote> {
    session().attack_points(track).unwrap()
}

/// Of each note, its event, its place in it, when it is heard and whether
/// it is attacked.
fn listed(track: &Track) -> Vec<(usize, usize, i64, bool)> {
    let list = |n: HeardNote| (n.event, n.note, n.at.0, n.attacked);
    heard(track).into_iter().map(list).collect()
}

fn alone(instrument: &Instrument, key: u8) -> i64 {
    let hz = crate::plan::tuning::key_hz(key, 0.0, 440.0);
    let note = Note::new(instrument.clone(), hz, ms(1_000));
    session().renderer().attack_point(&note).unwrap().0
}

/// A melody is heard as the run of the same notes, bows, slurs and lines alike.
#[test]
fn hears_a_melody_as_its_run() {
    // Starts and lengths: long, short, a rest, a repeat.
    let notes = [
        (60, 0, 400),
        (64, 400, 100),
        (62, 500, 100),
        (60, 1_000, 400),
        (60, 1_400, 400),
        (67, 1_800, 400),
    ];
    for instrument in [
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
        Instrument::Cello(Cello::default()),
        Instrument::Voice(Voice::new(Singer::female())),
    ] {
        let events = notes.iter().map(|&(key, at, long)| note(key, at, long));
        let track = Track::new(instrument.clone(), Style::Melody, events.collect())
            .variation(Variation::Same)
            .seed(5);
        let mut steps = Vec::new();
        let mut end = 0;
        for (key, at, long) in notes {
            if at > end {
                steps.push(Step::rest(ms(at - end)));
            }
            let hz = crate::plan::tuning::key_hz(key, 0.0, 440.0);
            steps.push(Step::note(hz, ms(long)));
            end = at + long;
        }
        let run = Run::new(instrument.clone(), steps).seed(5);
        let run = session().renderer().run_attack_points(&run).unwrap();
        let track = heard(&track);
        assert_eq!(track.len(), run.len());
        let slurred = track.iter().filter(|n| !n.attacked).count();
        assert!(slurred > 0, "{instrument:?}");
        for (i, (a, b)) in track.iter().zip(&run).enumerate() {
            assert_eq!((a.event, a.attacked), (i, b.attacked), "{instrument:?}");
            // To the sample that a clip starts at.
            assert!((a.at.0 - b.at.0).abs() <= 21, "{instrument:?}: {a:?} {b:?}");
        }
    }
}

/// Events in any order keep their places, a chord's notes theirs.
#[test]
fn names_the_written_notes() {
    let at = |key| alone(&piano(), key);
    let events = vec![
        note(72, 1_000, 400),
        Event::Chord(chord(&[64, 60], 0, 900)),
        note(48, 500, 400),
    ];
    for style in [Style::Harmony(Lead::Equal), Style::Harmony(Lead::None)] {
        let track = Track::new(piano(), style, events.clone());
        let expected = [
            (0, 0, 1_000_000 + at(72), true),
            (1, 0, at(64), true),
            (1, 1, at(60), true),
            (2, 0, 500_000 + at(48), true),
        ];
        assert_eq!(listed(&track), expected);
    }
}

/// Two notes of one pitch at one start are one stroke, heard for both; one
/// that starts while the stroke of its chord sounds is only held on.
#[test]
fn hears_notes_made_one() {
    let track = Track::new(
        piano(),
        Style::Harmony(Lead::Equal),
        vec![
            note(60, 0, 400),
            note(60, 0, 800),
            note(60, 20, 800),
            note(60, 1_500, 0),
        ],
    );
    // A note of no length is refused.
    assert!(session().attack_points(&track).is_err());
    let track = Track {
        events: track.events[..3].to_vec(),
        ..track
    };
    let at = alone(&piano(), 60);
    let expected = [
        (0, 0, at, true),
        (1, 0, at, true),
        (2, 0, 20_000.max(at), false),
    ];
    assert_eq!(listed(&track), expected);
}

/// What sounds late by the rules is heard late: a downbeat of the
/// harpsichord, a stroke's strings as level 1 strums them.
#[test]
fn counts_in_what_is_played_late() {
    let harpsichord = Instrument::Harpsichord(Harpsichord::default());
    let beat = |key, at, weight| {
        let note = TrackNote::new(Pitch::Key(key), ms(at), ms(600));
        Event::Note(note.weight(weight))
    };
    let events = vec![beat(60, 0, 1.0), beat(62, 600, 0.2)];
    let track = Track::new(harpsichord, Style::Melody, events);
    assert_eq!(
        listed(&track),
        [(0, 0, 30_000, true), (1, 0, 600_000, true)]
    );

    let keys = [52, 59, 64];
    let strum = chord(&keys, 250, 500);
    let track = Track::new(guitar(), Style::Strums, vec![Event::Chord(strum)])
        .variation(Variation::Same)
        .seed(3);
    let hz = |&key: &u8| crate::plan::tuning::key_hz(key, 0.0, 440.0);
    let level_1 = Chord::new(guitar(), keys.iter().map(hz).collect(), ms(500)).seed(3);
    let level_1 = session().renderer().attack_points(&level_1).unwrap();
    let expected = level_1.iter().enumerate();
    let expected: Vec<_> = expected
        .map(|(i, at)| (0, i, 250_000 + at.0, true))
        .collect();
    assert_eq!(listed(&track), expected);
}

#[test]
fn leaves_out_what_does_not_sound() {
    let events = vec![note(60, 0, 400), note(62, 1_000, 400), note(64, 3_500, 400)];
    for style in [Style::Melody, Style::Harmony(Lead::Equal)] {
        let track = Track::new(piano(), style, events.clone()).fade_out_at(ms(1_200));
        let events: Vec<usize> = heard(&track).iter().map(|n| n.event).collect();
        assert_eq!(events, [0, 1]);
    }
    let hits = vec![Event::Hit(hit(0)), Event::Hit(hit(250))];
    let track = Track::new(claves(), Style::Hits, hits);
    assert_eq!(listed(&track), [(0, 0, 0, true), (1, 0, 250_000, true)]);
    assert_eq!(listed(&Track::new(piano(), Style::Melody, vec![])), []);
}

/// A key let go with a release of its own is one note still, and so is one
/// held on by the pedal.
#[test]
fn hears_no_release() {
    let events = vec![note(60, 0, 400), note(60, 500, 400)];
    let track = Track::new(piano(), Style::Melody, events).note_end(NoteEnd::Release);
    let at = alone(&piano(), 60);
    let expected = [(0, 0, at, true), (1, 0, 500_000 + at, true)];
    assert_eq!(listed(&track), expected);
    let track = Track {
        pedal: vec![(ms(0), ms(2_000))],
        ..track
    };
    assert_eq!(listed(&track), expected);
}
