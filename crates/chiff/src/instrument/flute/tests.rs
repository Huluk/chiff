use crate::{Flute, Instrument, Join, Micros, Onset, Renderer, Run, Sound, Step};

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
