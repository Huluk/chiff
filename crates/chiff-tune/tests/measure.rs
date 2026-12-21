//! The measuring library on signals whose answer is known: synthetic ones
//! and chiff's own renders.

use std::f64::consts::PI;

use chiff::{Instrument, Micros, Note, Renderer, Singer, Sound, Voice};
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::cents;
use chiff_tune::measure::notes::{self, RATE};
use chiff_tune::measure::pitch::Track;

/// `seconds` of six harmonics at 1/n on a pitch of `hz(t)`, its level
/// rising linearly over `rise` seconds, appended to `x`.
fn sing(x: &mut Vec<f64>, seconds: f64, rise: f64, hz: impl Fn(f64) -> f64) {
    let dt = 1.0 / f64::from(RATE);
    let mut phase = 0.0;
    for i in 0..(seconds * f64::from(RATE)) as usize {
        let t = i as f64 * dt;
        let level = if rise > 0.0 { (t / rise).min(1.0) } else { 1.0 };
        x.push(
            0.1 * level
                * (1..=6)
                    .map(|n| (n as f64 * phase).sin() / n as f64)
                    .sum::<f64>(),
        );
        phase += 2.0 * PI * hz(t) * dt;
    }
}

fn silence(x: &mut Vec<f64>, seconds: f64) {
    x.extend(std::iter::repeat_n(
        0.0,
        (seconds * f64::from(RATE)) as usize,
    ));
}

/// What a pitch track reads of a vibrato `cents` deep at `hz`: the swing
/// averaged over one frame.
fn smeared(cents: f64, hz: f64) -> f64 {
    let x = PI * hz * Track::FRAME as f64 / f64::from(RATE);
    cents * x.sin() / x
}

#[test]
fn a_phrase_of_two_notes() {
    let mut x = Vec::new();
    silence(&mut x, 0.5);
    let low = 2.0 * f64::from(RATE) / 221.0;
    let high = low * 2f64.powf(2.0 / 12.0);
    sing(&mut x, 2.0, 0.08, |t| {
        let swing = if t < 0.3 {
            0.0
        } else {
            50.0 * (2.0 * PI * 5.5 * (t - 0.3)).sin()
        };
        low * 2f64.powf(swing / 1200.0)
    });
    sing(&mut x, 1.0, 0.0, |_| high);
    silence(&mut x, 0.5);

    let found = notes::notes(&x, RATE);
    assert_eq!(found.len(), 2, "{found:#?}");
    let (first, second) = (&found[0], &found[1]);

    assert!(first.phrase_start && !second.phrase_start);
    assert!((first.start - 0.5).abs() < 0.1, "{}", first.start);
    assert!((second.start - 2.5).abs() < 0.15, "{}", second.start);
    assert!(cents(first.f0, low).abs() < 3.0, "{}", first.f0);
    assert!(cents(second.f0, high).abs() < 1.0, "{}", second.f0);

    let rate = first.vibrato_rate.unwrap();
    assert!((rate - 5.5).abs() < 0.1, "{rate}");
    let extent = first.vibrato_cents.unwrap();
    assert!((extent - smeared(50.0, 5.5)).abs() < 3.0, "{extent}");
    let delay = first.vibrato_delay_ms.unwrap();
    assert!((delay - 300.0).abs() < 50.0, "{delay}");
    assert_eq!(second.vibrato_rate, None);
    let still = second.vibrato_cents.unwrap();
    assert!(still < 5.0, "{still}");

    let attack = first.attack_ms.unwrap();
    assert!((attack - 32.0).abs() <= 1.5, "{attack}");
    let slope = first.attack_slope_ms.unwrap();
    assert!((slope - 80.0).abs() < 3.0, "{slope}");
    assert_eq!((second.attack_ms, second.attack_slope_ms), (None, None));
}

#[test]
fn harmonics_are_read_about_the_held_middle_of_a_note() {
    let rate = f64::from(RATE);
    let mut x = Vec::new();
    silence(&mut x, 0.5);
    x.extend((0..(1.5 * rate) as usize).map(|i| {
        let t = i as f64 / rate;
        let phase = 2.0 * PI * 220.0 * t;
        let second = if t < 0.43 { 0.5 } else { 0.0 };
        0.1 * (phase.sin() + second * (2.0 * phase).sin() + (3.0 * phase).sin() / 3.0)
    }));
    silence(&mut x, 0.5);

    let found = notes::notes(&x, RATE);
    assert_eq!(found.len(), 1, "{found:#?}");
    let second = found[0].harmonics[1];
    assert!(second.is_none_or(|l| l < -70.0), "{second:?}");

    assert_eq!(notes::at_pitch(&x, RATE, &found[0], found[0].f0), found[0]);
    let low = notes::at_pitch(&x, RATE, &found[0], 110.0);
    assert_eq!(low.f0, 110.0);
    assert_eq!(low.harmonics[1], Some(0.0));
    assert!(
        low.harmonics[0].is_none_or(|l| l < -40.0),
        "{:?}",
        low.harmonics
    );
    assert_eq!(low.start, found[0].start);
}

#[test]
fn too_short_a_tone_is_no_note() {
    let mut x = Vec::new();
    silence(&mut x, 0.5);
    sing(&mut x, 0.2, 0.0, |_| 300.0);
    silence(&mut x, 0.5);
    assert_eq!(notes::notes(&x, RATE), []);
    assert_eq!(notes::notes(&x[..1000], RATE), []);
}

/// `instrument` at `hz` for `seconds`, rendered at 44.1 kHz and halved.
fn render(instrument: Instrument, hz: f64, seconds: i64) -> Audio {
    let mut renderer = Renderer::new(44_100).unwrap();
    let note = Note::new(instrument, hz, Micros::from_millis(seconds * 1000));
    let out = renderer.render(&Sound::Note(note)).unwrap();
    Audio {
        samples: out.samples.iter().map(|&v| f64::from(v)).collect(),
        rate: out.sample_rate,
    }
    .halved_to(RATE)
}

#[test]
fn chiffs_voice_sings_on_its_pitch_and_its_vibrato_as_asked() {
    let sung = |depth: f64| {
        let singer = Singer::male().vibrato_rate(5.5).vibrato_depth(depth);
        let audio = render(Instrument::Voice(Voice::new(singer)), 196.0, 3);
        let found = notes::notes(&audio.samples, audio.rate);
        assert_eq!(found.len(), 1, "{found:#?}");
        found[0].clone()
    };
    let straight = sung(0.0);
    assert!(cents(straight.f0, 196.0).abs() < 3.0, "{}", straight.f0);
    assert_eq!(straight.vibrato_rate, None);
    let swung = sung(50.0);
    let rate = swung.vibrato_rate.unwrap();
    assert!((rate - 5.5).abs() < 0.1, "{rate}");
    let extent = swung.vibrato_cents.unwrap();
    assert!((extent - smeared(50.0, 5.5)).abs() < 4.0, "{extent}");
}
