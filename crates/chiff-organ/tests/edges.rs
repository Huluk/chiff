//! The organ at the edges of what it renders, with its stops given.

use chiff::{Instrument, Micros, Note, Organ, Registration, Renderer, Run, Sound, Step};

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
