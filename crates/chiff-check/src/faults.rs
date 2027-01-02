//! Faults to hear in a sound by itself, whatever it sounded like before:
//! too loud, silent, a click, a gap, a sudden end. The limits lie well past
//! what chiff's sounds measured when they were set, noted at each.

use crate::renders::Render;

/// The peak limit, −1 dBFS, rounding aside.
const PEAK: f64 = 0.8901;

/// The last sample at most.
const END: f64 = 1e-3;

/// The last 3 ms against the whole sound, in dB: at most −30.5.
const TAIL_DB: f64 = -25.0;

/// Silence at the end, in ms, after a sound that had not [`FADED`]: 13 at
/// most, a voice among others.
const TRAILING_MS: f64 = 30.0;

/// The last 3 ms before silence against the whole sound, in dB, from which
/// down the silence is not heard as one: at note loudness about the last
/// step of 16 bits. A string is no longer rendered once it is inaudible, a
/// guitar's 160 ms before the end; what sounds until then is −83 at most.
const FADED: f64 = -80.0;

/// How far 10 ms may lie below both the 30 ms before and after, in dB:
/// 12 at most, two low partials beating.
const DIP_DB: f64 = 20.0;

/// How far a sample may stick out of the 10 ms around it, by its third
/// difference against their RMS: 17 at most, a nylon string's onset.
pub const CLICK: f64 = 30.0;

pub fn rms(samples: &[f64]) -> f64 {
    (samples.iter().map(|s| s * s).sum::<f64>() / samples.len().max(1) as f64).sqrt()
}

pub fn db(ratio: f64) -> f64 {
    20.0 * (ratio + 1e-12).log10()
}

/// The deepest 10 ms below their surroundings, in dB.
fn deepest_dip(samples: &[f64], rate: f64) -> f64 {
    let levels: Vec<f64> = samples
        .chunks_exact((0.01 * rate) as usize)
        .map(rms)
        .collect();
    let loudest = |levels: &[f64]| levels.iter().copied().fold(0.0, f64::max);
    levels
        .windows(7)
        .map(|w| db(loudest(&w[..3]).min(loudest(&w[4..])) / (w[3] + 1e-9)))
        .fold(0.0, f64::max)
}

/// The sample that sticks out most from the 5 ms on either side, and by how
/// many times their RMS. The first and last 5 ms are not heard for it.
pub fn sharpest_click(samples: &[f64], rate: f64) -> f64 {
    let d: Vec<f64> = samples
        .windows(4)
        .map(|w| w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0])
        .collect();
    let mut sums = vec![0.0];
    for v in &d {
        sums.push(sums[sums.len() - 1] + v * v);
    }
    let (around, own) = ((0.005 * rate) as usize, 4);
    (around..d.len().saturating_sub(around))
        .map(|i| {
            let of = |half: usize| sums[i + half + 1] - sums[i - half];
            let others = (of(around) - of(own)).max(0.0) / (2 * (around - own)) as f64;
            d[i].abs() / (others + 1e-12).sqrt()
        })
        .fold(0.0, f64::max)
}

/// What is wrong with `render`. A melody's notes may lie apart, and a detached
/// one end early.
pub fn faults(render: &Render) -> Vec<String> {
    let samples: Vec<f64> = render.samples.iter().map(|&s| f64::from(s)).collect();
    let rate = f64::from(render.rate);
    if !samples.iter().all(|s| s.is_finite()) {
        return vec!["samples not finite".to_string()];
    }
    let Some(last) = samples.iter().rposition(|&s| s != 0.0) else {
        return vec!["silent".to_string()];
    };
    let mut faults = Vec::new();
    let mut over = |what: &str, got: f64, limit: f64| {
        if got > limit {
            faults.push(format!("{what}: {got:.4}, over {limit}"));
        }
    };
    let peak = samples.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    over("peak", peak, PEAK);
    over("last sample", samples[samples.len() - 1].abs(), END);
    let tail = (0.003 * rate) as usize;
    let sounding = &samples[..=last];
    let end = &sounding[sounding.len().saturating_sub(tail)..];
    let left = db(rms(end) / rms(&samples));
    over("dB at the end", left, TAIL_DB);
    over("click", sharpest_click(&samples, rate), CLICK);
    if !render.name.contains("-melody") {
        let silence = (samples.len() - 1 - last) as f64 * 1000.0 / rate;
        if left > FADED {
            over("ms of silence at the end", silence, TRAILING_MS);
        }
        over("dB of a gap", deepest_dip(&samples, rate), DIP_DB);
    }
    faults
}

#[test]
fn every_sound_is_sound() {
    let rendered = crate::renders::render().expect("cases chiff renders");
    let faulty: Vec<String> = rendered
        .iter()
        .flat_map(|r| faults(r).into_iter().map(|f| format!("{}: {f}", r.name)))
        .collect();
    assert!(faulty.is_empty(), "{}", faulty.join("\n"));
}

/// Each planted in every sound but melodies and the metronome, whose sounds are
/// too short: at most so many go unheard. Those are what they should be: a
/// click in a bright tone, a note cut where it had faded (250 ms before its
/// end only the harp's of 12 s, a high one of the piano's half pedal and the plucked
/// cello's highest have), a quiet sound four times as loud.
#[test]
fn hears_planted_faults() {
    let rendered: Vec<Render> = crate::renders::render()
        .expect("cases chiff renders")
        .into_iter()
        .filter(|r| !r.name.contains("-melody") && !r.name.contains("metronome"))
        .collect();
    type Plant = fn(&mut Vec<f32>, usize);
    let plants: [(&str, Plant, usize); 7] = [
        (
            "a gap of 20 ms",
            |s, ms| {
                let m = s.len() / 2;
                s[m..m + 20 * ms].fill(0.0)
            },
            0,
        ),
        (
            "a click",
            |s, _| {
                let m = s.len() / 2;
                s[m] += 0.1
            },
            16,
        ),
        (
            "cut 60 ms early",
            |s, ms| {
                let n = s.len();
                s[n - 60 * ms..].fill(0.0)
            },
            127,
        ),
        (
            "cut 250 ms early",
            |s, ms| {
                let n = s.len();
                s[n - 250 * ms..].fill(0.0)
            },
            4,
        ),
        ("cut short", |s, _| s.truncate(s.len() * 2 / 3), 57),
        ("too loud", |s, _| s.iter_mut().for_each(|s| *s *= 4.0), 30),
        ("not finite", |s, _| s[100] = f32::NAN, 0),
    ];
    for (name, plant, unheard) in plants {
        let missed: Vec<&str> = rendered
            .iter()
            .filter(|r| {
                let mut planted = (*r).clone();
                plant(&mut planted.samples, r.rate as usize / 1000);
                faults(&planted).is_empty()
            })
            .map(|r| r.name.as_str())
            .collect();
        assert!(
            missed.len() <= unheard,
            "{name} not heard in {}: {missed:?}",
            missed.len()
        );
    }
}
