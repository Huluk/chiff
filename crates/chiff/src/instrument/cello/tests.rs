use super::wood::Wood;
use crate::synth::loudness::loudest_of;
use crate::{Cello, Error, Instrument, Join, Micros, Note, Renderer, Run, Samples, Sound, Step};

const RATE: u32 = 48_000;

fn render(sound: Sound, rate: u32) -> Samples {
    Renderer::new(rate).unwrap().render(&sound).unwrap()
}

fn cello(vibrato: f64) -> Instrument {
    Instrument::Cello(Cello::default().vibrato(vibrato))
}

fn hz(key: i32) -> f64 {
    440.0 * (f64::from(key - 69) / 12.0).exp2()
}

/// How strong `samples` are at `hz`.
fn at(samples: &[f32], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &x) in samples.iter().enumerate() {
        let t = i as f64 / samples.len() as f64;
        let (sin, cos) = (core::f64::consts::TAU * hz * i as f64 / f64::from(RATE)).sin_cos();
        let x = f64::from(x) * (0.5 - 0.5 * (core::f64::consts::TAU * t).cos());
        re += x * cos;
        im += x * sin;
    }
    re.hypot(im)
}

/// Every note is as loud as any other instrument's, held or not, its peak
/// within bounds, and ends in silence.
#[test]
fn plays_at_note_loudness() {
    for rate in [22_050, 44_100, RATE] {
        for key in [36, 43, 52, 57, 69, 81] {
            let note = Note::new(cello(1.0), hz(key), Micros::from_millis(1_500));
            let samples = render(Sound::Note(note), rate).samples;
            let loud = loudest_of(&samples, rate, &mut Vec::new());
            assert!((loud + 16.0).abs() < 2.0, "{key} at {rate}: {loud}");
            assert!(samples.iter().all(|x| x.abs() <= 0.891));
            assert!(samples.last().unwrap().abs() < 1e-4);
        }
    }
}

/// An open string is played open whatever A4 it is tuned to.
#[test]
fn keeps_its_strings_at_any_a4() {
    for a4 in [392.0, 415.0, 440.0, 466.0] {
        let Instrument::Cello(cello) = cello(1.0).strung_to(a4) else {
            panic!("a cello")
        };
        for open in [36, 43, 50, 57] {
            let key = super::key_on(&cello, hz(open) * a4 / 440.0);
            let string = super::strings::string_of(key);
            assert_eq!(string.lowest, f64::from(open), "{a4}");
        }
    }
}

#[test]
fn plays_the_pitch_asked_for() {
    for key in [36, 48, 57, 72] {
        let note = Note::new(cello(0.0), hz(key), Micros::from_millis(2_000));
        let samples = render(Sound::Note(note), RATE).samples;
        let held = &samples[24_000..90_000];
        // The third partial, against a quarter of a tone either way.
        let near = at(held, 3.0 * hz(key));
        for off in [0.97, 1.03] {
            let beside = near / at(held, 3.0 * hz(key) * off);
            assert!(beside > 4.0, "{key}: {beside}");
        }
    }
}

/// The wood answers as measured, at any rate: strongest at 180 Hz, weak
/// between there and 270 Hz, falling from 2 kHz on.
#[test]
fn sounds_through_the_wood() {
    for rate in [44_100, RATE, 96_000] {
        let wood = Wood::new(rate);
        let db = |hz: f64| 20.0 * wood.gain_at(hz).log10();
        assert!(db(182.0) > db(235.0) + 5.0, "{rate}");
        assert!(db(182.0) > db(65.0) + 12.0, "{rate}");
        assert!(db(2000.0) > db(8000.0) + 12.0, "{rate}");
    }
    // What it radiates is what it says it does.
    let wood = Wood::new(RATE);
    let mut tap = vec![0.0; 3 * RATE as usize];
    tap[0] = 1.0;
    let rings: Vec<f64> = wood.radiate(&tap);
    for hz in [100.0, 300.0, 1000.0, 5000.0] {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in rings.iter().enumerate() {
            let (sin, cos) = (core::f64::consts::TAU * hz * i as f64 / f64::from(RATE)).sin_cos();
            re += x * cos;
            im -= x * sin;
        }
        assert!((re.hypot(im) / wood.gain_at(hz) - 1.0).abs() < 1e-6);
    }
}

/// A note's fundamental finds no gap between the resonances of the wood that a
/// vibrato would swing it into.
#[test]
fn has_no_gaps_in_the_wood_at_the_bottom() {
    let wood = Wood::new(RATE);
    let db: Vec<f64> = (0..400)
        .map(|i| 65.0 * (f64::from(i) * 5.0 / 1200.0).exp2())
        .map(|hz| 20.0 * wood.gain_at(hz).log10())
        .collect();
    let most = |of: &[f64]| of.iter().copied().fold(f64::MIN, f64::max);
    for (i, around) in db.windows(21).enumerate() {
        let gap = most(&around[..10]).min(most(&around[11..])) - around[10];
        assert!(gap < 2.5, "{gap} dB, {} cents from 65 Hz", 5 * (i + 10));
    }
}

/// The swing of the string goes on as the bow turns: no note starts against
/// the one before, which would leave a hole.
#[test]
fn turns_without_a_hole() {
    for key in [45, 52, 54, 59] {
        for seed in 0..6 {
            let note = || match Step::note(hz(key), Micros::from_millis(500)) {
                Step::Note(note) => Step::Note(crate::StepNote {
                    join: Join::Onset(crate::Onset::Natural),
                    ..note
                }),
                rest => rest,
            };
            let run = Run::new(cello(0.0), vec![note(), note()]).seed(seed);
            let samples = render(Sound::Run(run), RATE).samples;
            // The fundamental over 40 ms, beside the first note's.
            let strong = |from: usize| at(&samples[from..from + 1_920], hz(key));
            let held = strong(14_400);
            let least = (22_560..26_400).step_by(240).map(strong);
            let falls = 20.0 * (least.fold(f64::MAX, f64::min) / held).log10();
            assert!(falls > -14.0, "{key}, {seed}: {falls}");
        }
    }
}

/// A bow is eased before the next one, on another string as on its own.
#[test]
fn eases_a_bow_before_it_leaves_for_another_string() {
    let falls = |to: i32, seed| {
        let steps = [50, to].map(|key| Step::note(hz(key), Micros::from_millis(500)));
        let run = Run::new(cello(0.0), steps.into()).seed(seed);
        let samples = render(Sound::Run(run), RATE).samples;
        let power = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32;
        10.0 * (power(&samples[16_800..20_160]) / power(&samples[22_560..24_000])).log10()
    };
    for seed in 0..6 {
        let (turns, crosses) = (falls(52, seed), falls(57, seed));
        assert!(
            (turns - crosses).abs() < 0.3,
            "{seed}: {turns} and {crosses}"
        );
    }
}

/// A run of one note is that note, held as much longer as it starts sooner.
#[test]
fn plays_a_run_of_one_note_as_the_note() {
    for ms in [300, 1_000] {
        let (hz, length) = (hz(43), Micros::from_millis(ms));
        let run = Run::new(cello(1.0), vec![Step::note(hz, length)]).seed(3);
        let run = render(Sound::Run(run), RATE);
        let sooner = Micros((run.lead_in as i64 * 1_000_000 + 47_999) / 48_000);
        let note = Note::new(cello(1.0), hz, Micros(length.0 + sooner.0)).seed(3);
        let heard = Renderer::new(RATE).unwrap().attack_point(&note).unwrap();
        assert!((heard.0 - sooner.0).abs() <= 1_000, "{ms} ms: {heard:?}");
        let note = render(Sound::Note(note), RATE);
        assert!(note.samples == run.samples, "{ms} ms");
        assert_eq!(note.held, run.held);
    }
}

/// In a short rest the bow stays on the string: a dip, no silence. A longer one
/// is silent once the string has rung out.
#[test]
fn stays_on_the_string_in_a_short_rest() {
    let quietest = |rest: i64| {
        let note = |key| Step::note(hz(key), Micros::from_millis(500));
        let steps = vec![note(50), Step::Rest(Micros::from_millis(rest)), note(57)];
        let samples = render(Sound::Run(Run::new(cello(1.0), steps)), RATE).samples;
        let power = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32;
        let held = power(&samples[9_600..19_200]);
        let rest = &samples[24_000..24_000 + 48 * rest as usize];
        let least = rest.chunks(960).map(power).fold(f32::MAX, f32::min);
        10.0 * (least / held).log10()
    };
    assert!((-20.0..-3.0).contains(&quietest(80)), "{}", quietest(80));
    assert!(quietest(1_000) < -40.0, "{}", quietest(1_000));
}

#[test]
fn draws_a_run_from_its_seed() {
    let step = |key, join| match Step::note(hz(key), Micros::from_millis(400)) {
        Step::Note(note) => Step::Note(crate::StepNote { join, ..note }),
        rest => rest,
    };
    let run = |seed| {
        let steps = vec![
            step(43, Join::Auto),
            step(50, Join::Slur),
            step(52, Join::Slur),
            Step::Rest(Micros::from_millis(200)),
            step(52, Join::Auto),
        ];
        render(Sound::Run(Run::new(cello(1.0), steps).seed(seed)), RATE)
    };
    let (one, other) = (run(1), run(2));
    assert_eq!(one.held, one.lead_in + 86_400);
    assert_eq!(one.samples.len(), one.held + 28_800);
    assert_eq!(one.samples, run(1).samples);
    assert_ne!(one.samples, other.samples);
}

#[test]
fn refuses_a_vibrato_out_of_range() {
    let note = Note::new(cello(1.5), 220.0, Micros::from_millis(500));
    let refused = Renderer::new(RATE).unwrap().render(&Sound::Note(note));
    assert_eq!(refused.unwrap_err(), Error::InvalidVibrato { vibrato: 1.5 });
}
