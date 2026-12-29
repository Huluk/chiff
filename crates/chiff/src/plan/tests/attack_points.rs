//! Notes begun sooner, so that they are heard when they are written.

use super::*;
use crate::{Harp, OnBeat, TrackChord};

/// The sample each placement of `track` begins at, from the track's 0.
fn begins(track: &Track) -> (Vec<i64>, u64) {
    let plan = session().plan(track).unwrap();
    let lead_in = plan.lead_in();
    let from_0 = |p: &Placement| p.at as i64 - lead_in as i64;
    (plan.placements().iter().map(from_0).collect(), lead_in)
}

fn samples(time: Micros) -> i64 {
    time.0 * 48 / 1000
}

/// Only what begins before 0 leads in.
#[test]
fn leads_in_by_what_begins_before_0() {
    let hz = |key: u8| 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2();
    let flute = Instrument::Flute(Flute::default());
    let alone = Note::new(flute.clone(), hz(72), ms(1000));
    let after = session().renderer().attack_point(&alone).unwrap();
    for start in [0, 5, 500] {
        let track = Track::new(flute.clone(), Style::Melody, vec![note(72, start, 1000)]);
        let (at, lead_in) = begins(&track);
        let expected = samples(ms(start)) - samples(after);
        assert!((at[0] - expected).abs() <= 1, "{start}: {at:?}");
        assert_eq!(lead_in as i64, (-at[0]).max(0));
        let held = session().plan(&track).unwrap().held();
        assert_eq!(held - lead_in, samples(ms(start + 1000)) as u64);
    }
}

/// A note stops for the next where that begins, short of a repeat by as much as
/// ever.
#[test]
fn stops_a_note_where_the_next_begins() {
    let piano = Track::new(
        piano(),
        Style::Melody,
        vec![note(60, 500, 500), note(60, 1000, 500)],
    );
    let plan = session().plan(&piano.note_end(NoteEnd::Fade)).unwrap();
    let [first, second] = plan.placements() else {
        panic!("two notes")
    };
    let gap = second.at - (first.at + first.count as u64);
    assert!(gap.abs_diff(samples(ms(50)) as u64) <= 1, "{gap}");
}

fn roll(chord: TrackChord) -> Track {
    let harp = Instrument::Harp(Harp::default());
    Track::new(harp, Style::Single, vec![Event::Chord(chord)])
}

/// The note named is heard at the chord's start, whichever way it is rolled.
#[test]
fn rolls_a_chord_onto_the_beat() {
    let keys = [60, 64, 67, 72];
    let chord = || {
        let pitches = keys.iter().map(|&key| Pitch::Key(key)).collect();
        TrackChord::new(pitches, ms(0), ms(1000))
    };
    for direction in [Direction::Rising, Direction::Falling] {
        let hz = keys.map(|key| 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2());
        let harp = Instrument::Harp(Harp::default());
        let alone = Chord::new(harp, hz.to_vec(), ms(1000)).direction(direction);
        let heard = session().renderer().attack_points(&alone).unwrap();
        let (first, last) = (*heard.iter().min().unwrap(), *heard.iter().max().unwrap());
        assert!(last.0 - first.0 > 40_000);
        for (on_beat, note) in [
            (OnBeat::Highest, heard[3]),
            (OnBeat::First, first),
            (OnBeat::Last, last),
        ] {
            let track = roll(chord().direction(direction).on_beat(on_beat));
            let lead_in = begins(&track).1 as i64;
            assert!(
                (lead_in - samples(note)).abs() <= 1,
                "{direction:?} {on_beat:?}"
            );
        }
    }
    // Offsets count from the chord's start.
    let offsets = [0, 30, 60, 90].map(ms).to_vec();
    for on_beat in [OnBeat::Highest, OnBeat::Last] {
        let track = roll(
            chord()
                .spread(Spread::Offsets(offsets.clone()))
                .on_beat(on_beat),
        );
        assert!(begins(&track).1 < samples(ms(20)) as u64);
    }
}

/// A stroke rolled up to the beat stops the one before as it begins.
#[test]
fn stops_a_strum_as_the_next_begins() {
    let chord = |start| {
        let pitches = [52, 59, 64].map(Pitch::Key).to_vec();
        Event::Chord(TrackChord::new(pitches, ms(start), ms(500)))
    };
    let track = Track::new(guitar(), Style::Strums, vec![chord(0), chord(500)]);
    let plan = session().plan(&track.note_end(NoteEnd::Fade)).unwrap();
    let [first, second] = plan.placements() else {
        panic!("two strokes")
    };
    assert!(second.at < plan.lead_in() + samples(ms(500)) as u64);
    assert!((first.at + first.count as u64).abs_diff(second.at) <= 1);
}
