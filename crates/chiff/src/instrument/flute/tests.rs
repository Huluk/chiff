use super::attack_at;
use crate::{
    Flute, FluteKind, FluteSound, Instrument, Join, Micros, Note, Onset, Renderer, Run, Sound, Step,
};

/// Joins beyond Tontreffer's runs: an explicit join stands for what Auto
/// chooses, and Auto never slurs across a rest, however short.
#[test]
fn joins_as_the_steps_say() {
    let render = |steps: Vec<Step>| {
        let run = Run::new(Instrument::Flute(Flute::default()), steps);
        Renderer::new(8000)
            .unwrap()
            .render(&Sound::Run(run))
            .unwrap()
            .samples
    };
    let ms = Micros::from_millis;
    let (a, b) = (440.0, 494.0);
    let joined = |join| vec![Step::note(a, ms(300)), Step::joined(b, ms(100), join)];
    let slurred = render(joined(Join::Auto));
    assert_eq!(slurred, render(joined(Join::Slur)));
    assert_ne!(slurred, render(joined(Join::Onset(Onset::Natural))));
    let tongued = |join| vec![Step::note(a, ms(300)), Step::joined(b, ms(300), join)];
    assert_eq!(
        render(tongued(Join::Auto)),
        render(tongued(Join::Onset(Onset::Tongued {
            attack_fraction: 0.45
        })))
    );
    // Let go before the rest, the first sounds on into it for its release.
    let rested = |rest: i64| {
        let steps = vec![
            Step::note(a, ms(100)),
            Step::rest(ms(rest)),
            Step::note(b, ms(100)),
        ];
        let samples = render(steps);
        let ends = 800 + 8 * rest as usize;
        let last = samples[ends - 8..ends].iter();
        last.fold(0.0f32, |peak, s| peak.max(s.abs()))
    };
    for rest in [1, 15, 16, 249] {
        let left = rested(rest);
        assert!(left < 0.01, "slurred across a rest of {rest} ms: {left}");
    }
}

/// How bright `samples` are: the power of their steps against their own.
fn brightness(samples: &[f32]) -> f64 {
    let power = |values: &mut dyn Iterator<Item = f32>| -> f64 {
        values.map(|v| f64::from(v).powi(2)).sum()
    };
    power(&mut samples.windows(2).map(|w| w[1] - w[0])) / power(&mut samples.iter().copied())
}

/// Up high a strong note speaks sooner and a gentle one later, but never so
/// late that a tongued note goes on too early; low notes keep their attack.
#[test]
fn the_attack_of_high_notes_follows_emphasis() {
    let kinds = [
        FluteKind::Bass,
        FluteKind::Alto,
        FluteKind::Concert,
        FluteKind::Piccolo,
    ];
    for alone in kinds.map(Some).into_iter().chain([None]) {
        for midi in 48..=108 {
            let hz = crate::pitch::hz_of(f64::from(midi));
            let at = |emphasis| attack_at(hz, emphasis, alone).0;
            if midi < 79 {
                assert_eq!([at(-1.0), at(1.0)], [at(0.0); 2], "{alone:?} {midi}");
            } else if midi > 79 {
                assert!(at(1.0) < at(0.5) && at(0.5) < at(0.0), "{alone:?} {midi}");
                assert!(at(0.0) <= at(-0.5) && at(-0.5) <= at(-1.0));
                assert!(at(-1.0) <= at(0.0).max(380_000), "{alone:?} {midi}");
            }
        }
    }
    let hz = crate::pitch::hz_of(86.0);
    assert!(attack_at(hz, -1.0, None) > attack_at(hz, 0.0, None).times(1.5));
}

/// A gentle note is duller, the more the farther, on every kind and where they
/// blend; a strong one is brighter up to E6.
#[test]
fn emphasis_brightens() {
    let mut renderer = Renderer::new(48_000).unwrap();
    let only = FluteSound::Only;
    for (sound, keys) in [
        (FluteSound::Blend, vec![48.0, 51.0, 57.5, 72.0, 86.0, 93.0]),
        (only(FluteKind::Bass), vec![48.0, 60.0, 71.0]),
        (only(FluteKind::Alto), vec![55.0, 62.0, 71.0]),
        (only(FluteKind::Concert), vec![59.0, 76.5, 84.0, 95.0]),
        (only(FluteKind::Piccolo), vec![74.0, 90.0, 106.0]),
    ] {
        for midi in keys {
            let bright = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|emphasis| {
                let flute = Flute::default().sound(sound).vibrato(0.0);
                let hz = crate::pitch::hz_of(midi);
                let note = Note::new(Instrument::Flute(flute), hz, Micros::from_millis(600))
                    .emphasis(emphasis);
                brightness(&renderer.render(&Sound::Note(note)).unwrap().samples)
            });
            assert!(
                bright[..3].is_sorted_by(|a, b| a < b),
                "{sound:?} {midi} {bright:?}"
            );
            if midi < 89.0 {
                assert!(
                    bright[2..].is_sorted_by(|a, b| a < b),
                    "{sound:?} {midi} {bright:?}"
                );
            }
        }
    }
}
