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

/// How bright `samples` are: the power of their steps against their own.
fn brightness(samples: &[f32]) -> f64 {
    let power = |values: &mut dyn Iterator<Item = f32>| -> f64 {
        values.map(|v| f64::from(v).powi(2)).sum()
    };
    power(&mut samples.windows(2).map(|w| w[1] - w[0])) / power(&mut samples.iter().copied())
}

/// A strong note is brighter and a gentle one duller, the more the farther,
/// on both kinds and where they blend.
#[test]
fn emphasis_brightens() {
    let mut renderer = Renderer::new(48_000).unwrap();
    for sound in [
        ClarinetSound::Blend,
        ClarinetSound::Only(ClarinetKind::Bass),
        ClarinetSound::Only(ClarinetKind::BFlat),
    ] {
        for midi in [36.0, 47.0, 53.0, 60.0, 67.5, 76.0, 84.0, 90.0] {
            let bright = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|emphasis| {
                let played = Instrument::Clarinet(Clarinet::default().sound(sound));
                let hz = crate::pitch::hz_of(midi);
                let note = Note::new(played, hz, Micros::from_millis(600)).emphasis(emphasis);
                brightness(&renderer.render(&Sound::Note(note)).unwrap().samples)
            });
            let rises = bright.windows(2).all(|pair| pair[0] < pair[1]);
            assert!(rises, "{sound:?} {midi} {bright:?}");
        }
    }
}

/// Each note of a run has its own emphasis, tongued, going on and slurred
/// alike, and leaves the others as they were.
#[test]
fn each_step_of_a_run_has_its_emphasis() {
    const RATE: usize = 48_000;
    // Tongued and going on, slurred, and the first pitch again.
    let notes = [
        (72.0, 800, Join::Auto),
        (76.0, 400, Join::Slur),
        (72.0, 800, Join::Auto),
    ];
    let mut renderer = Renderer::new(RATE as u32).unwrap();
    // Each note's middle, away from the joins.
    let mut middles = |emphases: [f64; 3]| {
        let step = |(&(midi, ms, join), emphasis)| {
            let hz = crate::pitch::hz_of(midi);
            Step::joined(hz, Micros::from_millis(ms), join).emphasis(emphasis)
        };
        let steps = notes.iter().zip(emphases).map(step).collect();
        let run = renderer.render(&Sound::Run(Run::new(clarinet(), steps)));
        let run = run.unwrap();
        [(200, 600), (900, 1100), (1400, 1800)].map(|(from, to)| {
            let at = |ms: usize| run.lead_in + ms * RATE / 1000;
            run.samples[at(from)..at(to)].to_vec()
        })
    };
    let plain = middles([0.0; 3]);
    for changed in 0..notes.len() {
        for emphasis in [-1.0, 1.0] {
            let mut emphases = [0.0; 3];
            emphases[changed] = emphasis;
            let played = middles(emphases);
            for (i, (played, plain)) in played.iter().zip(&plain).enumerate() {
                if i != changed {
                    assert_eq!(played, plain, "{i} {emphases:?}");
                    continue;
                }
                let brighter = brightness(played) > brightness(plain);
                assert_eq!(brighter, emphasis > 0.0, "{i} {emphases:?}");
            }
        }
    }
}
