//! Single strokes of a guitar's track under the palm.

use super::*;
use crate::PalmMute;

fn muted(key: u8, start: i64, length: i64) -> Event {
    let note = TrackNote::new(Pitch::Key(key), ms(start), ms(length));
    Event::Note(note.palm_mute(PalmMute::USUAL))
}

/// Muted or not, each note at its key and time is as in a track of its kind alone.
#[test]
fn mutes_the_strokes_that_ask_for_it() {
    for style in [
        Style::Melody,
        Style::Harmony(Lead::Highest),
        Style::Harmony(Lead::Equal),
        Style::Strums,
    ] {
        let ids = |events| {
            let track = Track::new(guitar(), style.clone(), events);
            let plan = session().plan(&track).unwrap();
            let held = plan.placements().iter().filter(|p| !p.release);
            let id = |p: &crate::plan::Placement| plan.clips()[p.clip].id().as_str().to_owned();
            held.map(id).collect::<Vec<_>>()
        };
        let mixed = ids(vec![
            note(45, 0, 300),
            muted(45, 300, 300),
            note(45, 600, 300),
        ]);
        let open = ids(vec![note(45, 0, 300)]);
        let palm = ids(vec![muted(45, 0, 300)]);
        assert_eq!(mixed, [&open[..], &palm, &open].concat(), "{style:?}");
        assert!(palm[0].ends_with("-palm50-s0"), "{palm:?}");
    }
    let struck = || chord(&[40, 47, 52], 0, 300).palm_mute(PalmMute::FIRM);
    for style in [Style::Single, Style::Strums, Style::Harmony(Lead::Highest)] {
        let track = Track::new(guitar(), style, vec![Event::Chord(struck())]);
        let plan = session().plan(&track).unwrap();
        for clip in plan.clips() {
            assert_eq!(clip.sound().palm_mute(), PalmMute::FIRM);
        }
    }
}

/// In strums a palm that comes down stops all strings, also those not struck; one
/// that lies there already, or is lifted, only those struck.
#[test]
fn a_palm_coming_down_stops_the_strings() {
    let first_ends = |before, after| {
        let stroke = |keys: &[u8], start, palm| {
            Event::Chord(chord(keys, start, 2000 - start).palm_mute(PalmMute::percent(palm)))
        };
        let events = vec![
            stroke(&[40, 47, 52, 56, 59, 64], 0, before),
            stroke(&[40, 47], 500, after),
        ];
        let track = Track::new(guitar(), Style::Strums, events).note_end(NoteEnd::Fade);
        let plan = at_once().plan(&track).unwrap();
        let first = plan.placements().iter().filter(|p| p.at < 48 * 400);
        first.map(|p| p.at + p.count as u64).max().unwrap()
    };
    for (before, after, stops) in [
        (0, 50, true),
        (25, 50, true),
        (0, 0, false),
        (50, 50, false),
        (50, 0, false),
    ] {
        let ends = first_ends(before, after);
        assert_eq!(ends <= 48 * 500, stops, "{before} {after}: {ends}");
    }
}

#[test]
fn refuses_a_palm_on_other_instruments() {
    let refused = |instrument, style, event| {
        let track = Track::new(instrument, style, vec![event]);
        session().plan(&track).unwrap_err()
    };
    let unsupported = |instrument| Error::Unsupported {
        instrument,
        what: Capability::PalmMute,
    };
    let struck = || Event::Chord(chord(&[60, 64], 0, 300).palm_mute(PalmMute::USUAL));
    let harp = || Instrument::Harp(Harp::default());
    for style in [Style::Strums, Style::Single, Style::Harmony(Lead::Highest)] {
        for event in [struck(), muted(60, 0, 300)] {
            let error = refused(harp(), style.clone(), event);
            assert_eq!(error, unsupported(InstrumentKind::Harp));
        }
    }
    let plain = Instrument::PlainTone(PlainTone::default());
    let error = refused(plain, Style::Single, struck());
    assert_eq!(error, unsupported(InstrumentKind::PlainTone));
    let error = refused(piano(), Style::Melody, muted(60, 0, 300));
    assert_eq!(error, unsupported(InstrumentKind::Piano));
}
