//! The organ's swell box.

use chiff::{
    Event, Instrument, Micros, Note, Organ, Part, Pitch, Registration, Renderer, Session, Sound,
    Style, Swell, Timeline, Track, TrackNote,
};

fn organ(swell: Swell) -> Instrument {
    let bright = Organ::default().registration(Registration::BRIGHT);
    Instrument::Organ(bright.swell(swell))
}

fn render(sound: &Sound) -> Vec<f32> {
    let renderer = Renderer::new(48_000).unwrap();
    let mut renderer = renderer.with_data(chiff_organ::data());
    renderer.render(sound).unwrap().samples
}

fn note(hz: f64, swell: Swell) -> Vec<f32> {
    render(&Sound::Note(Note::new(organ(swell), hz, Micros(500_000))))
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
    let session = Session::new(48_000).unwrap().with_data(chiff_organ::data());
    let melody = |swell| {
        let c4 = Pitch::Exact {
            key: 60,
            cents: 1200.0 * (261.6f64 / 261.6255653).log2(),
        };
        let note = TrackNote::new(c4, Micros(0), Micros(500_000));
        let track = Track::new(organ(swell), Style::Melody, vec![Event::Note(note)]);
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
    let session = Session::new(48_000).unwrap().with_data(chiff_organ::data());
    let mixed = |swells: &[Swell]| {
        let mut timeline = Timeline::new(48_000).unwrap();
        for &swell in swells {
            let c4 = Pitch::Exact {
                key: 60,
                cents: 1200.0 * (261.6f64 / 261.6255653).log2(),
            };
            let note = TrackNote::new(c4, Micros(0), Micros(500_000));
            let track = Track::new(organ(swell), Style::Melody, vec![Event::Note(note)]);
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
