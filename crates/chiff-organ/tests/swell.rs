//! The organ's swell box.

use chiff::testing::plan_of;
use chiff::{
    Capability, Chord, Error, Event, Harpsichord, Instrument, InstrumentKind, Lead, Micros, Note,
    Organ, Part, Pitch, Registration, Renderer, Session, Sound, Style, Swell, Timeline, Track,
    TrackChord, TrackNote,
};

fn organ() -> Instrument {
    Instrument::Organ(Organ::default().registration(Registration::BRIGHT))
}

fn session() -> Session {
    Session::new(48_000).unwrap().with_data(chiff_organ::data())
}

/// `key` in the box at `swell`, from `start` for `length`, in ms.
fn played(key: u8, start: i64, length: i64, swell: Swell) -> TrackNote {
    let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
    TrackNote::new(Pitch::Key(key), start, length).swell(swell)
}

fn render(sound: &Sound) -> Vec<f32> {
    let renderer = Renderer::new(48_000).unwrap();
    let mut renderer = renderer.with_data(chiff_organ::data());
    renderer.render(sound).unwrap().samples
}

fn note(hz: f64, swell: Swell) -> Vec<f32> {
    render(&Sound::Note(
        Note::new(organ(), hz, Micros(500_000)).swell(swell),
    ))
}

/// The level of `samples` in dB, and of their steps from one to the next, which
/// counts high partials more.
fn levels(samples: &[f32]) -> (f64, f64) {
    let db = |sum: f64| 10.0 * sum.log10();
    let steps = samples.windows(2).map(|w| f64::from(w[1] - w[0]).powi(2));
    let all = samples.iter().map(|&s| f64::from(s).powi(2));
    (db(all.sum()), db(steps.sum()))
}

#[test]
fn gets_quieter_and_duller_as_it_closes() {
    for hz in [65.4, 261.6, 1046.5] {
        let (open, open_high) = levels(&note(hz, Swell::OPEN));
        let mut before = (0.0, 0.0);
        for percent in [75, 50, 25, 0] {
            let (all, high) = levels(&note(hz, Swell::percent(percent)));
            let taken = (open - all, open_high - high);
            let step = (taken.0 - before.0, taken.1 - before.1);
            assert!((1.0..4.0).contains(&step.0), "{hz} {percent}: {step:?}");
            assert!((1.0..4.0).contains(&step.1), "{hz} {percent}: {step:?}");
            assert!(taken.1 >= taken.0 - 0.1, "{hz} {percent}: {taken:?}");
            before = taken;
        }
        assert!((5.0..14.0).contains(&before.0), "{hz}: {before:?}");
    }
}

#[test]
fn takes_as_much_from_a_melody_as_from_a_note() {
    let session = session();
    let melody = |swell| {
        let c4 = Pitch::Exact {
            key: 60,
            cents: 1200.0 * (261.6f64 / 261.6255653).log2(),
        };
        let note = TrackNote::new(c4, Micros(0), Micros(500_000)).swell(swell);
        let track = Track::new(organ(), Style::Melody, vec![Event::Note(note)]);
        session.render(&track).unwrap().samples
    };
    let taken = levels(&melody(Swell::OPEN)).0 - levels(&melody(Swell::CLOSED)).0;
    let of_note = levels(&note(261.6, Swell::OPEN)).0 - levels(&note(261.6, Swell::CLOSED)).0;
    assert!((taken - of_note).abs() < 0.2, "{taken} {of_note}");
}

#[test]
fn counts_more_than_open_as_open() {
    assert_eq!(Swell::percent(255), Swell::OPEN);
    assert_eq!(Swell::percent(0), Swell::CLOSED);
    assert_eq!(Swell::percent(30).open(), 30);
    assert_eq!(format!("{:?}", Swell::percent(30)), "Swell(30 %)");
}

#[test]
fn keeps_two_openings_of_one_note_apart_in_a_timeline() {
    let session = session();
    let mixed = |swells: &[Swell]| {
        let mut timeline = Timeline::new(48_000).unwrap();
        for &swell in swells {
            let c4 = Pitch::Exact {
                key: 60,
                cents: 1200.0 * (261.6f64 / 261.6255653).log2(),
            };
            let note = TrackNote::new(c4, Micros(0), Micros(500_000)).swell(swell);
            let track = Track::new(organ(), Style::Melody, vec![Event::Note(note)]);
            let part = Part::track(&session, &track.gain_db(-12.0)).unwrap();
            timeline.add(part).unwrap();
        }
        while timeline.render_next(0).unwrap() {}
        let mut out = vec![0.0; timeline.samples() as usize];
        timeline.mixer().fill(&mut out);
        out
    };
    let (open, closed) = (mixed(&[Swell::OPEN]), mixed(&[Swell::CLOSED]));
    let both = mixed(&[Swell::OPEN, Swell::CLOSED]);
    assert!(levels(&open).0 > levels(&closed).0 + 5.0);
    for ((a, b), sum) in open.iter().zip(&closed).zip(&both) {
        assert!((a + b - sum).abs() < 1e-5);
    }
}

#[test]
fn takes_as_much_from_a_chord_as_from_its_notes() {
    let hz = [261.6, 329.6, 392.0];
    let chord = |swell| {
        let chord = Chord::new(organ(), hz.to_vec(), Micros(500_000));
        levels(&render(&Sound::Chord(chord.swell(swell)))).0
    };
    let of_note = |swell| levels(&note(329.6, swell)).0;
    let taken = chord(Swell::OPEN) - chord(Swell::CLOSED);
    let from_note = of_note(Swell::OPEN) - of_note(Swell::CLOSED);
    assert!((taken - from_note).abs() < 1.0, "{taken} {from_note}");
}

/// Each note, in any style, sounds as in a track whose box stays where it is for that note.
#[test]
fn opens_as_far_as_each_note_asks() {
    let echo = Swell::percent(25);
    let session = session();
    for style in [Style::Melody, Style::Harmony(Lead::Equal)] {
        let ids = |events: Vec<Event>| {
            let track = Track::new(organ(), style.clone(), events);
            let plan = plan_of(&session, &track).unwrap();
            let id = |p: &chiff::testing::Placement| plan.clips()[p.clip].id().as_str().to_owned();
            plan.placements().iter().map(id).collect::<Vec<_>>()
        };
        let one = |swell| ids(vec![Event::Note(played(60, 0, 300, swell))]);
        let (open, echoed) = (one(Swell::OPEN), one(echo));
        assert!(echoed[0].contains("-swell25-"), "{echoed:?}");
        assert!(!open[0].contains("swell"), "{open:?}");
        let mixed = [Swell::OPEN, echo, Swell::OPEN];
        let mixed = (0..)
            .zip(mixed)
            .map(|(i, swell)| Event::Note(played(60, 300 * i, 300, swell)));
        let wanted = [&open[..], &echoed, &open].concat();
        assert_eq!(ids(mixed.collect()), wanted, "{style:?}");
    }
    let pitches = vec![Pitch::Key(60), Pitch::Key(64)];
    let chord = TrackChord::new(pitches, Micros(0), Micros(300_000)).swell(echo);
    for style in [Style::Single, Style::Harmony(Lead::Highest)] {
        let track = Track::new(organ(), style, vec![Event::Chord(chord.clone())]);
        for clip in plan_of(&session, &track).unwrap().clips() {
            assert!(clip.id().as_str().contains("-swell25-"), "{:?}", clip.id());
        }
    }
}

/// Two hands may play at two openings at once; a key held through to the next chord is
/// struck anew where that opens the box otherwise.
#[test]
fn strikes_a_shared_key_again_at_another_opening() {
    let session = session();
    let strikes = |second| {
        let events = vec![
            Event::Note(played(60, 0, 500, Swell::OPEN)),
            Event::Note(played(64, 0, 500, Swell::OPEN)),
            Event::Note(played(60, 500, 500, second)),
            Event::Note(played(65, 500, 500, second)),
        ];
        let track = Track::new(organ(), Style::Harmony(Lead::None), events);
        plan_of(&session, &track).unwrap().placements().len()
    };
    assert_eq!(strikes(Swell::OPEN), 3);
    assert_eq!(strikes(Swell::CLOSED), 4);
}

#[test]
fn refuses_a_closed_box_on_other_instruments() {
    let harpsichord = || Instrument::Harpsichord(Harpsichord::default());
    let refused = Error::Unsupported {
        instrument: InstrumentKind::Harpsichord,
        what: Capability::Swell,
    };
    let half = Swell::percent(50);
    let note = Note::new(harpsichord(), 440.0, Micros(300_000)).swell(half);
    let chord = Chord::new(harpsichord(), vec![440.0], Micros(300_000)).swell(half);
    let mut renderer = Renderer::new(48_000).unwrap();
    for sound in [Sound::Note(note), Sound::Chord(chord)] {
        assert_eq!(renderer.render(&sound).unwrap_err(), refused);
    }
    let chord = TrackChord::new(vec![Pitch::Key(60)], Micros(0), Micros(300_000)).swell(half);
    for style in [Style::Single, Style::Harmony(Lead::Highest)] {
        for event in [
            Event::Note(played(60, 0, 300, half)),
            Event::Chord(chord.clone()),
        ] {
            let track = Track::new(harpsichord(), style.clone(), vec![event]);
            assert_eq!(session().render(&track).unwrap_err(), refused);
        }
    }
}

/// A piece's estimate goes down with the box as its measured loudness does.
#[test]
fn is_estimated_as_quiet_as_it_gets() {
    let session = session();
    let loudness = |registration, key, swell| {
        let organ = Instrument::Organ(Organ::default().registration(registration));
        let notes = vec![Event::Note(played(key, 0, 1000, swell))];
        let track = Track::new(organ, Style::Melody, notes);
        let mut timeline = Timeline::new(48_000).unwrap();
        timeline
            .add(Part::track(&session, &track).unwrap())
            .unwrap();
        while timeline.render_next(0).unwrap() {}
        (timeline.estimate(), timeline.measure().unwrap().loudest)
    };
    for (registration, within) in [
        (Registration::SOFT, 3.0),
        (Registration::PLENUM, 3.0),
        (Registration::TRUMPET, 4.0),
    ] {
        for key in [36, 60, 84] {
            let open = loudness(registration, key, Swell::OPEN);
            for percent in [50, 0] {
                let closed = loudness(registration, key, Swell::percent(percent));
                let (estimated, taken) = (open.0 - closed.0, open.1 - closed.1);
                assert!(
                    (estimated - taken).abs() < within,
                    "{registration:?} {key} {percent}: {estimated} for {taken}"
                );
            }
        }
    }
}
