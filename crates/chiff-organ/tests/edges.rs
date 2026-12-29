//! The organ at the edges of what it renders, with its stops given.

use chiff::{
    Error, Event, Flute, Instrument, Lead, Micros, Note, Organ, OrganStop, Pitch, Registration,
    Renderer, Run, Session, Sound, Step, Style, Track, TrackNote,
};

use chiff::__hz_of_note as hz;

const PRESETS: [Registration; 9] = [
    Registration::SOFT,
    Registration::LIGHT,
    Registration::BRIGHT,
    Registration::PLENUM,
    Registration::TRUMPET,
    Registration::OBOE,
    Registration::FLUTES,
    Registration::FULL,
    Registration::KRUMMHORN,
];

/// Alone a stop repeats after a period of its own pipe: 300 samples for an 8′.
#[test]
fn sounds_each_stop_at_its_pitch() {
    let mut renderer = Renderer::new(48_000)
        .unwrap()
        .with_data(chiff_organ::data());
    for &stop in OrganStop::ALL {
        if stop == OrganStop::MixtureIV {
            continue;
        }
        let organ = Organ::default().registration(Registration::new(&[stop]));
        let note = Note::new(Instrument::Organ(organ), 160.0, Micros::from_millis(1000));
        let out = renderer.render(&Sound::Note(note)).unwrap().samples;
        let period = (300.0 * stop.footage() / 8.0).round() as usize;
        let off = |by: usize| -> f32 {
            let differs = |i: usize| (out[i] - out[i + by]).powi(2);
            (24_000..36_000).map(differs).sum()
        };
        let power: f32 = (24_000..36_000).map(|i| out[i].powi(2)).sum();
        assert!(off(period) < 0.1 * power, "{stop:?}");
        assert!(off(period / 2) > 0.5 * power, "{stop:?}");
    }
}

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
    let flute = Registration::new(&[OrganStop::Flute4]);
    let note = |registration, hz| {
        let organ = Instrument::Organ(Organ::default().registration(registration));
        Sound::Note(Note::new(organ, hz, Micros(100_000)))
    };
    for (registration, silent) in [(octave, 11_025.0), (flute, 11_025.0), (quint, 7_350.0)] {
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
            vec![first, Step::rest(Micros(200_000)), second],
        );
        let run = renderer.render(&Sound::Run(run)).unwrap();
        (run.lead_in, run.samples)
    };
    let (lead_in, lower) = run([Some(72), Some(72)]);
    assert_eq!(lower, run([None, None]).1);
    let (its_lead_in, upper) = run([Some(73), Some(73)]);
    assert_ne!(upper, lower);
    let (_, mixed) = run([Some(72), Some(73)]);
    assert_ne!(mixed, lower);
    // In the rest, each run from its 0 on.
    let rest = 200 * 24;
    let (mixed_rest, upper_rest) = (lead_in + rest, its_lead_in + rest);
    assert_eq!(mixed[..mixed_rest], lower[..mixed_rest]);
    assert_eq!(mixed[mixed_rest..], upper[upper_rest..]);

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

/// A key struck again in the next chord is held through it where a line leads,
/// and struck anew where all are equal, at gains of their own.
#[test]
fn strikes_a_key_anew_in_a_harmony_of_equals() {
    let half = Micros::from_millis(500);
    let note = |key, start, gain_db| {
        Event::Note(TrackNote::new(Pitch::Key(key), start, half).gain_db(gain_db))
    };
    let events = vec![
        note(60, Micros(0), 0.0),
        note(67, Micros(0), -6.0),
        note(60, half, -3.0),
        note(69, half, 0.0),
    ];
    let session = Session::new(48_000).unwrap().with_data(chiff_organ::data());
    let plan = |lead| {
        let organ = Instrument::Organ(Organ::default());
        let track = Track::new(organ, Style::Harmony(lead), events.clone());
        chiff::testing::plan_of(&session, &track).unwrap()
    };
    assert_eq!(plan(Lead::Highest).placements().len(), 3);
    let equals = plan(Lead::Equal);
    // Which of two keys struck together starts first depends on their pipes.
    let gain = |of: &[_], key: i32| {
        let is_key = |p: &&chiff::testing::Placement| {
            equals.clips()[p.clip]
                .id()
                .as_str()
                .contains(&format!("-k{key}-"))
        };
        let placed: Vec<_> = of.iter().filter(is_key).collect();
        assert_eq!(placed.len(), 1, "{key}");
        (20.0 * (placed[0].gain * placed[0].level).log10()).round() as i64
    };
    let (first, second) = equals.placements().split_at(2);
    assert_eq!([gain(first, 60), gain(first, 67)], [0, -6]);
    assert_eq!([gain(second, 60), gain(second, 69)], [-3, 0]);
}
