use crate::{
    Clarinet, ClarinetKind, ClarinetSound, Error, Instrument, Join, Micros, Note, Onset, Renderer,
    Run, Sound, Step,
};

fn clarinet() -> Instrument {
    Instrument::Clarinet(Clarinet::default())
}

/// The blend is the bass clarinet up to G♯2 and the B♭ clarinet above D3,
/// notes and runs alike; between, and where the kinds overlap, each sounds
/// its own way.
#[test]
fn a_kind_alone_is_the_blend_where_it_plays_alone() {
    let mut renderer = Renderer::new(8000).unwrap();
    let mut both = |midi: f64, sound| {
        let hz = crate::pitch::hz_of(midi);
        let played = Instrument::Clarinet(Clarinet::default().sound(sound));
        let length = Micros::from_millis(200);
        let note = Note::new(played.clone(), hz, length);
        let run = Run::new(played, vec![Step::note(hz, length), Step::note(hz, length)]);
        [Sound::Note(note), Sound::Run(run)].map(|s| renderer.render(&s).unwrap().samples)
    };
    let only = ClarinetSound::Only;
    for midi in [36.0, 40.0, 43.9] {
        let blend = both(midi, ClarinetSound::Blend);
        assert_eq!(blend, both(midi, only(ClarinetKind::Bass)), "{midi}");
    }
    for midi in [51.0, 60.0, 72.5, 90.0] {
        let blend = both(midi, ClarinetSound::Blend);
        assert_eq!(blend, both(midi, only(ClarinetKind::BFlat)), "{midi}");
        assert_ne!(blend, both(midi, only(ClarinetKind::Bass)), "{midi}");
    }
    let between = both(47.0, ClarinetSound::Blend);
    assert_ne!(between, both(47.0, only(ClarinetKind::Bass)));
    assert_ne!(between, both(47.0, only(ClarinetKind::BFlat)));
}

/// Renders pitches up to half the sample rate and refuses it.
#[test]
fn refuses_pitches_from_half_the_rate() {
    for rate in [8_000, 44_100, 192_000] {
        let half = f64::from(rate) / 2.0;
        let mut renderer = Renderer::new(rate).unwrap();
        let note = |hz| Sound::Note(Note::new(clarinet(), hz, Micros(20_000)));
        let below = renderer.render(&note(f64::next_down(half))).unwrap();
        assert!(below.samples.iter().all(|s| s.is_finite()), "{rate}");
        assert_eq!(
            renderer.render(&note(half)).unwrap_err(),
            Error::InvalidPitch { hz: half, at: None }
        );
    }
}

/// An explicit join stands for what Auto chooses: a slur into a note
/// shorter than 120 ms, else a tongued start in 0.4 of the attack.
#[test]
fn joins_as_the_steps_say() {
    let render = |length, join| {
        let ms = Micros::from_millis;
        let steps = vec![
            Step::note(440.0, ms(300)),
            Step::joined(494.0, ms(length), join),
        ];
        let run = Run::new(clarinet(), steps);
        Renderer::new(8000)
            .unwrap()
            .render(&Sound::Run(run))
            .unwrap()
            .samples
    };
    assert_eq!(render(100, Join::Auto), render(100, Join::Slur));
    let tongued = Join::Onset(Onset::Tongued {
        attack_fraction: 0.4,
    });
    assert_eq!(render(300, Join::Auto), render(300, tongued));
}
