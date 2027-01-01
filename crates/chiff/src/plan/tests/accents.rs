//! Accents by weight of the harpsichord in a harmony: by time.

use super::*;
use crate::Hand;

fn harpsichord() -> Instrument {
    Instrument::Harpsichord(Harpsichord::default())
}

fn weighed(key: u8, start: i64, length: i64, weight: f64) -> TrackNote {
    TrackNote::new(Pitch::Key(key), ms(start), ms(length)).weight(weight)
}

/// Where each held note starts and stops, in ms, in order of start.
fn held(instrument: Instrument, notes: Vec<TrackNote>) -> Vec<(u64, u64)> {
    let events = notes.into_iter().map(Event::Note).collect();
    let track = Track::new(instrument, Style::Harmony(Lead::Highest), events);
    let plan = at_once().plan(&track).unwrap();
    let held = plan.placements().iter().filter(|p| !p.release);
    held.map(|p| (p.at / 48, (p.at + p.count as u64) / 48))
        .collect()
}

/// A downbeat starts late in both hands at once, by its shortest note, and
/// ends as written; weak beats are let go early, each by its own length.
#[test]
fn accents_a_harpsichords_harmony_by_time() {
    let notes = vec![
        weighed(72, 0, 120, 1.0),
        weighed(48, 0, 1200, 1.0).hand(Hand::Lower),
        weighed(74, 600, 600, 0.3),
        weighed(76, 1200, 600, 0.5),
        weighed(77, 1800, 200, 0.15),
        // As the other hand has it: no weight of its own.
        TrackNote::new(Pitch::Key(79), ms(2000), ms(600)),
        weighed(50, 2000, 600, 1.0).hand(Hand::Lower),
    ];
    assert_eq!(
        held(harpsichord(), notes),
        [
            (20, 120),
            (20, 1200),
            (600, 1092),
            (1200, 1800),
            (1800, 1930),
            (2030, 2600),
            (2030, 2600),
        ]
    );
}

/// A single chord with no rest before it starts on time, after one late.
#[test]
fn starts_a_chord_alone_on_time() {
    let chord = |start| {
        let keys = [48, 64, 67].into_iter();
        keys.map(|key| weighed(key, start, 600, 1.0)).collect()
    };
    assert_eq!(held(harpsichord(), chord(0)), [(0, 600); 3]);
    assert_eq!(held(harpsichord(), chord(500)), [(530, 1100); 3]);
}

/// Without weights nothing moves, nor with them on the piano, which accents by
/// loudness.
#[test]
fn moves_no_other_harmony() {
    let plain = |weight: Option<f64>| -> Vec<TrackNote> {
        let note = |key, start| TrackNote {
            weight,
            ..TrackNote::new(Pitch::Key(key), ms(start), ms(500))
        };
        vec![note(60, 0), note(67, 0), note(62, 500)]
    };
    let written = [(0, 500), (0, 500), (500, 1000)];
    assert_eq!(held(harpsichord(), plain(None)), written);
    for weight in [0.3, 1.0] {
        let unweighted = held(piano(), plain(None));
        assert_eq!(held(piano(), plain(Some(weight))), unweighted);
    }
}
