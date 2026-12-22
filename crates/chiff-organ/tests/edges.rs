//! The organ at the edges of what it renders, with its stops given.

use chiff::{
    Error, Instrument, Micros, Note, Organ, OrganStop, Registration, Renderer, Run, Sound, Step,
};

use chiff::__hz_of_note as hz;

const BIT_EXACT: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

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
        for (length, samples) in [(Micros(20), 0), (Micros(21), 1)] {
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

fn fnv(samples: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[test]
fn plays_keys_past_its_compass_with_the_edge_keys() {
    let mut renderer = Renderer::new(44_100)
        .unwrap()
        .with_data(chiff_organ::data());
    let trumpet = Instrument::Organ(Organ::default().registration(Registration::TRUMPET));
    // E1, F1, C7, C♯7; F1 and C7 at A4 = 440 Hz as in fixtures.txt.
    let keys = [
        (28.0, None),
        (29.0, Some(0x613f_cb11_de42_c539)),
        (96.0, Some(0x4c27_7c11_49ce_ef1c)),
        (97.0, None),
    ];
    for a4 in [415.0, 440.0, 480.0] {
        for (key, fixture) in keys {
            let hz = hz(key) * (a4 / 440.0);
            let note = Note::new(trumpet.clone(), hz, Micros(1_000_000)).seed(0);
            let out = renderer.render(&Sound::Note(note)).unwrap().samples;
            assert!(
                out.iter().all(|s| s.is_finite()) && out.iter().any(|&s| s != 0.0),
                "{a4} {key}"
            );
            if let (440.0, Some(hash), true) = (a4, fixture, BIT_EXACT) {
                assert_eq!(fnv(&out), hash, "{key}");
            }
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
