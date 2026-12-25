//! The organ at the edges of what it renders, with its stops given.

use chiff::{
    Error, Flute, Instrument, Micros, Note, Organ, OrganStop, Registration, Renderer, Run, Sound,
    Step,
};

use chiff::__hz_of_note as hz;

const PRESETS: [Registration; 6] = [
    Registration::SOFT,
    Registration::LIGHT,
    Registration::BRIGHT,
    Registration::PLENUM,
    Registration::TRUMPET,
    Registration::OBOE,
];

#[test]
fn renders_notes_of_no_and_one_sample_finite() {
    let mut renderer = Renderer::new(48_000)
        .unwrap()
        .with_data(chiff_organ::data());
    for registration in PRESETS {
        let organ = Instrument::Organ(Organ::default().registration(registration));
        for (length, samples) in [(Micros(20), 0), (Micros(21), 1 + 3840)] {
            for seed in [0, 2_813_085_257] {
                let note = Note::new(organ.clone(), 220.0, length).seed(seed);
                let out = renderer.render(&Sound::Note(note)).unwrap().samples;
                assert_eq!(out.len(), samples, "{registration:?} {seed}");
                assert!(
                    out.iter().all(|s| s.is_finite()),
                    "{registration:?} {length:?} {seed}"
                );
            }
        }
    }
}

#[test]
fn plays_keys_past_its_compass_with_the_edge_keys() {
    let mut renderer = Renderer::new(44_100)
        .unwrap()
        .with_data(chiff_organ::data());
    let trumpet = Instrument::Organ(Organ::default().registration(Registration::TRUMPET));
    // E1, F1, C7, C♯7.
    let keys = [28.0, 29.0, 96.0, 97.0];
    for a4 in [415.0, 440.0, 480.0] {
        for key in keys {
            let hz = hz(key) * (a4 / 440.0);
            let note = Note::new(trumpet.clone(), hz, Micros(1_000_000)).seed(0);
            let out = renderer.render(&Sound::Note(note)).unwrap().samples;
            assert!(
                out.iter().all(|s| s.is_finite()) && out.iter().any(|&s| s != 0.0),
                "{a4} {key}"
            );
        }
    }
}

#[test]
fn falls_silent_where_no_drawn_rank_lies_below_half_the_rate() {
    let mut renderer = Renderer::new(44_100)
        .unwrap()
        .with_data(chiff_organ::data());
    let octave = Registration::new(&[OrganStop::Octave4]);
    let quint = Registration::new(&[OrganStop::Quint2_2_3]);
    let note = |registration, hz| {
        let organ = Instrument::Organ(Organ::default().registration(registration));
        Sound::Note(Note::new(organ, hz, Micros(100_000)))
    };
    for (registration, silent) in [(octave, 11_025.0), (quint, 7_350.0)] {
        for (drawn, hz) in [(registration, silent - 0.01), (Registration::LIGHT, silent)] {
            let out = renderer.render(&note(drawn, hz)).unwrap().samples;
            assert!(
                out.iter().all(|s| s.is_finite()) && out.iter().any(|&s| s != 0.0),
                "{drawn:?} {hz}"
            );
        }
        assert_eq!(
            renderer.render(&note(registration, silent)),
            Err(Error::InvalidPitch {
                hz: silent,
                at: None
            })
        );
    }
    let two = Instrument::Organ(
        Organ::default().registration(Registration::new(&[OrganStop::Superoctave2])),
    );
    let on = |key| Sound::Note(Note::new(two.clone(), 6_000.0, Micros(100_000)).key(key));
    assert!(renderer.render(&on(73)).is_ok());
    assert_eq!(
        renderer.render(&on(72)),
        Err(Error::InvalidPitch {
            hz: 6_000.0,
            at: None
        })
    );
}

#[test]
fn reads_the_key_pressed_for_the_break_back_the_reeds_and_the_edges() {
    let mut renderer = Renderer::new(24_000)
        .unwrap()
        .with_data(chiff_organ::data());
    let mut render = |stops: &[OrganStop], hz: f64, key: Option<u8>| {
        let organ = Instrument::Organ(Organ::default().registration(Registration::new(stops)));
        let mut note = Note::new(organ, hz, Micros(100_000));
        note.key = key;
        renderer.render(&Sound::Note(note)).unwrap().samples
    };
    let bright = Registration::BRIGHT.stops().collect::<Vec<_>>();
    let plenum = Registration::PLENUM.stops().collect::<Vec<_>>();
    // A key at A4 = 415 Hz lies near the key below at 440: without a key,
    // its ranks break back as on the key below.
    let at_415 = |key: u8| hz(f64::from(key)) * (415.0 / 440.0);
    for (stops, from) in [
        (&bright, 73),
        (&plenum, 67),
        (&plenum, 72),
        (&plenum, 79),
        (&plenum, 84),
    ] {
        let below = render(stops, at_415(from - 1), None);
        assert_eq!(render(stops, at_415(from - 1), Some(from - 1)), below);
        let today = render(stops, at_415(from), None);
        assert_eq!(render(stops, at_415(from), Some(from - 1)), today);
        assert_ne!(render(stops, at_415(from), Some(from)), today, "{from}");
    }
    let reeds = [OrganStop::Principal8, OrganStop::Trumpet8, OrganStop::Oboe8];
    let a4 = render(&reeds, 440.0, None);
    assert_eq!(render(&reeds, 440.0, Some(69)), a4);
    for key in [68, 70] {
        assert_ne!(render(&reeds, 440.0, Some(key)), a4, "{key}");
    }
    for (edge, past) in [(29, 28), (96, 97)] {
        let hz = at_415(edge);
        assert_eq!(
            render(&reeds, hz, Some(past)),
            render(&reeds, hz, Some(edge)),
            "{past}"
        );
    }
}

#[test]
fn renders_a_runs_notes_once_per_pitch_and_key() {
    let mut renderer = Renderer::new(24_000)
        .unwrap()
        .with_data(chiff_organ::data());
    let organ = Instrument::Organ(Organ::default().registration(Registration::BRIGHT));
    // C♯5 at A4 = 415 Hz, near C5 at 440: BRIGHT's ranks break back
    // between keys 72 and 73.
    let at_415 = hz(73.0) * (415.0 / 440.0);
    let mut run = |keys: [Option<u8>; 2]| {
        let [first, second] = keys.map(|key| {
            let step = Step::note(at_415, Micros(100_000));
            key.map_or(step.clone(), |key| step.key(key))
        });
        let run = Run::new(
            organ.clone(),
            vec![first, Step::rest(Micros(100_000)), second],
        );
        renderer.render(&Sound::Run(run)).unwrap().samples
    };
    let lower = run([Some(72), Some(72)]);
    assert_eq!(lower, run([None, None]));
    let upper = run([Some(73), Some(73)]);
    assert_ne!(upper, lower);
    let mixed = run([Some(72), Some(73)]);
    assert_ne!(mixed, lower);
    let second = 200 * 24;
    assert_eq!(mixed[..second], lower[..second]);
    assert_eq!(mixed[second..], upper[second..]);

    let flute = Instrument::Flute(Flute::default());
    let note = Note::new(flute, 440.0, Micros(100_000));
    let mut render = |note: Note| renderer.render(&Sound::Note(note)).unwrap().samples;
    assert_eq!(render(note.clone().key(60)), render(note));
}

#[test]
fn draws_a_run_from_its_seed() {
    let mut renderer = Renderer::new(48_000)
        .unwrap()
        .with_data(chiff_organ::data());
    let organ = Instrument::Organ(Organ::default().registration(Registration::PLENUM));
    let steps = vec![
        Step::note(220.0, Micros(200_000)),
        Step::rest(Micros(50_000)),
        Step::note(330.0, Micros(200_000)),
    ];
    let mut render = |seed| {
        let run = Run::new(organ.clone(), steps.clone()).seed(seed);
        renderer.render(&Sound::Run(run)).unwrap().samples
    };
    let first = render(0);
    for seed in [1, u64::MAX] {
        let other = render(seed);
        assert_eq!(other.len(), first.len());
        assert!(other.iter().all(|s| s.is_finite()));
        assert_ne!(other, first, "{seed}");
    }
    let empty = Run::new(organ, Vec::new());
    assert!(
        renderer
            .render(&Sound::Run(empty))
            .unwrap()
            .samples
            .is_empty()
    );
}

#[test]
fn credits_the_recordings() {
    assert_eq!(chiff_organ::STOPS.credits(), chiff_organ::CREDITS);
    assert!(!chiff_organ::CREDITS.is_empty());
}

/// Up to where it is let go a note is the same however long it is held, but
/// for a wind noise 40 dB below it; then its pipes close over 80 ms.
#[test]
fn lets_a_note_go_after_its_length() {
    let mut renderer = Renderer::new(24_000)
        .unwrap()
        .with_data(chiff_organ::data());
    for registration in [Registration::BRIGHT, Registration::TRUMPET] {
        let organ = Instrument::Organ(Organ::default().registration(registration));
        let note = |millis| {
            Note::new(organ.clone(), 220.0, Micros::from_millis(millis))
                .key(57)
                .seed(2)
        };
        let long = renderer.render(&Sound::Note(note(4000))).unwrap();
        for millis in [60, 700, 1450, 2000] {
            let whole = renderer.render(&Sound::Note(note(millis))).unwrap();
            let held = 24 * millis as usize;
            assert_eq!((whole.held, whole.samples.len()), (held, held + 1920));
            let power = |of: &dyn Fn(usize) -> f32| (0..held).map(|i| of(i).powi(2)).sum::<f32>();
            let off = power(&|i| whole.samples[i] - long.samples[i]);
            let share = off / power(&|i| long.samples[i]);
            assert!(share < 1e-4, "{registration:?} {millis}: {share}");
            let release = renderer.render(&Sound::Release(note(millis))).unwrap();
            assert!(whole.samples[held..] == release.samples);
        }
    }
}
