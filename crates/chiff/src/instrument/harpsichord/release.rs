//! The harpsichord's release: a key let go, its jacks falling back, their
//! cloths damping the strings as they ring.

use super::body::{THUD, direct, swell_in};
use super::{HarpsichordRegistration, PEAK, RELEASE, SWELLS, Strings};
use crate::renderer::Scratch;
use crate::synth::body::Burst;
use crate::synth::curve::{Curve, curve_at, duration_at};
use crate::synth::let_go::{Level, Ringing, damping};
use crate::synth::{TAPS, double_rate};
use crate::time::{Micros, samples_for};

/// Seconds in which the damped strings fall by 1/e: the medians by region
/// of the keyboard over the French, unnamed, Italian and English
/// harpsichords of VCSL (Versilian Studios, CC0), each partial's fall by
/// 15 dB once it is damped, alike from the first partials to those at
/// 6 kHz. The Flemish one, recorded from afar, decays with its room and is
/// left out. Measured again in `tuning/harpsichord`.
const DAMPED: &Curve = &[
    (36, 0.14),
    (48, 0.058),
    (60, 0.036),
    (72, 0.033),
    (84, 0.018),
];

/// The jacks falling back, as three bands of noise and each one's level in
/// dB below the note's first 0.3 s, over its first 30 ms: so that the noise
/// between the partials of a release lies in each octave from 60 Hz to
/// 8 kHz within 4 dB of the medians over the same recordings, much the
/// same from the bass to the treble. The instruments differ by more than
/// that: the Italian one's middle keys are far quieter below 500 Hz.
const JACKS: [(Burst, f64); 3] = [
    (
        Burst {
            lowest: 60.0,
            highest: 500.0,
            fade: Micros(85_000),
        },
        26.0,
    ),
    (
        Burst {
            lowest: 500.0,
            highest: 2000.0,
            fade: Micros(65_000),
        },
        33.0,
    ),
    (
        Burst {
            lowest: 2000.0,
            highest: 8000.0,
            fade: Micros(47_000),
        },
        35.0,
    ),
];

/// Sets the noise of the jacks apart from the thud of the note's start.
const JACK_SEED: u64 = 0x6a61_636b;

/// The shortest a release is, for the jacks to fade.
const SHORTEST: Micros = Micros(400_000);

/// How many times [`DAMPED`] a release lasts: the strings fall by 50 dB.
const FALLS: f64 = 5.8;

/// How long the end of a release fades out.
const FADE: Micros = Micros(100_000);

/// How long a note is rendered to find its level: any note rendered as
/// long or longer has the same, as the planner's clips are.
const LEVELLED: Micros = Micros(580_000);

/// How long before the key is let go the synthesis starts: longer than
/// the swell, and than the filters take to forget that it starts there.
const BEFORE: Micros = Micros(40_000);

/// How long the release of the note at `hz` sounds: 400 ms, in the bass up
/// to 812 ms.
pub(crate) fn length(hz: f64) -> Micros {
    let falls = Micros((FALLS * curve_at(DAMPED, hz) * 1e6).round() as i64);
    falls.max(SHORTEST)
}

/// Appends what sounds of the harpsichord's note of `registration` at `hz`
/// with `seed` from `held` on, when its key is let go: from the very sample
/// the note, rendered for longer than `held`, would go on with, at its
/// level. Returns how many samples it appended.
pub(crate) fn render(
    registration: HarpsichordRegistration,
    hz: f64,
    held: Micros,
    seed: u64,
    sample_rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let strings = Strings::of(registration, hz, sample_rate);
    sound_from(&strings, hz, held, seed, sample_rate, true, scratch, out)
}

/// [`render`] of `strings` where `let_go`; otherwise the note held on, its
/// end faded as a release's.
#[allow(clippy::too_many_arguments)]
fn sound_from(
    strings: &Strings,
    hz: f64,
    held: Micros,
    seed: u64,
    sample_rate: u32,
    let_go: bool,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let level = Level::held(scratch, |scratch| {
        let (note, start) = strings.plucked(hz, sample_rate, LEVELLED, seed);
        Level::of(note, Some(start), sample_rate, RELEASE, PEAK, scratch)
    });
    let start = level
        .start
        .unwrap_or_else(|| strings.plucked(hz, sample_rate, LEVELLED, seed).1);

    let count = samples_for(length(hz), sample_rate) as usize;
    let at = samples_for(held, sample_rate) as usize;
    let seconds = if let_go {
        curve_at(DAMPED, hz)
    } else {
        f64::INFINITY
    };
    let mut sound = ringing_on(strings, hz, seconds, sample_rate, at, count);
    if at < THUD.samples(sample_rate) {
        let thumps = THUD.unlevelled(at + count, hz, seed, sample_rate);
        for (value, &noise) in sound.iter_mut().zip(thumps.iter().skip(at)) {
            *value += start.noise * noise;
        }
    }
    // No longer than the note they are levelled against.
    let rate = strings.rate;
    let jacks = samples_for(LEVELLED, rate) as usize * (sample_rate / rate) as usize;
    for (burst, below) in JACKS.iter().filter(|_| let_go) {
        let seed = seed ^ JACK_SEED ^ burst.lowest.to_bits();
        let noise = burst.unlevelled(count.min(jacks), hz, seed, sample_rate);
        let gain = Burst::gain(&noise, start.loud, sample_rate, *below);
        for (value, &noise) in sound.iter_mut().zip(&noise) {
            *value += gain * noise;
        }
    }
    let fade = samples_for(FADE, sample_rate) as usize;
    level.finish(&sound, fade, out);
    count
}

/// `strings` through their soundboard, ringing since the note's first
/// sample and damped from sample `at` on to 1/e in `seconds`: `count`
/// samples from there, at `sample_rate`. Damped a little after `at`, where the interpolation to
/// the full rate no longer reaches back before it.
fn ringing_on(
    strings: &Strings,
    hz: f64,
    seconds: f64,
    sample_rate: u32,
    at: usize,
    count: usize,
) -> Vec<f64> {
    let rate = strings.rate;
    let times = (sample_rate / rate) as usize;
    let damped = at.div_ceil(times) + TAPS;
    let from = (at / times).saturating_sub(samples_for(BEFORE, rate) as usize);
    let length = (at + count).div_ceil(times) + TAPS - from;

    let low = Ringing::of(&strings.low, rate);
    let force = low.force(from, length, damped, damping(seconds, rate));
    let states = if from == 0 {
        Vec::new()
    } else {
        low.board_before(&strings.soundboard, from)
    };
    let mut sound = strings.soundboard.radiate_from(&force, &states);
    if times == 2 {
        sound = double_rate(&sound);
    }
    let high = Ringing::of(&strings.high, sample_rate).force(
        times * from,
        times * length,
        times * damped,
        damping(seconds, sample_rate),
    );
    for (value, &high) in sound.iter_mut().zip(&direct(sample_rate).radiate(&high)) {
        *value += high;
    }
    if from == 0 {
        swell_in(&mut sound, sample_rate, duration_at(SWELLS, hz));
    }
    let start = at - times * from;
    sound[start..start + count].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Harpsichord, Instrument, MAX_RELEASE, Note, Renderer, Sound};

    fn note(hz: f64, length: Micros, seed: u64) -> Note {
        Note::new(Instrument::Harpsichord(Harpsichord::default()), hz, length).seed(seed)
    }

    /// The release starts as the note, held on, goes on: at every pitch,
    /// rate and time, from the first samples of the swell to where the
    /// strings have all but died away.
    #[test]
    fn goes_on_from_the_note() {
        for (rate, hz, seed) in [
            (48_000, 27.5, 0),
            (48_000, 65.406, 3),
            (44_100, 261.626, 0),
            (44_101, 440.0, 1),
            (22_050, 440.0, 0),
            (48_000, 1046.502, 0),
            (48_000, 4186.0, 0),
            (96_000, 180.0, 9),
        ] {
            let mut renderer = Renderer::new(rate).unwrap();
            let long = note(hz, Micros(6_500_000), seed);
            let long = renderer.render(&Sound::Note(long)).unwrap().samples;
            let mut scratch = Scratch::default();
            for held in [
                21, 1_000, 12_345, 45_678, 60_001, 299_999, 1_000_000, 5_500_000,
            ] {
                let held = Micros(held);
                let at = samples_for(held, rate) as usize;
                let mut on = Vec::new();
                let strings = Strings::of(HarpsichordRegistration::FULL, hz, rate);
                sound_from(&strings, hz, held, seed, rate, false, &mut scratch, &mut on);
                let unfaded = on.len() - samples_for(FADE, rate) as usize;
                for (i, (&a, &b)) in long[at..].iter().zip(&on).take(unfaded).enumerate() {
                    assert!((a - b).abs() < 2e-7, "{rate} {hz} {held:?} {i}: {a} {b}");
                }
                // Let go, it starts on the same sample.
                let release = Sound::Release(note(hz, held, seed));
                let release = renderer.render(&release).unwrap().samples;
                assert!((release[0] - long[at]).abs() < 2e-7, "{rate} {hz} {held:?}");
            }
        }
    }

    /// The strings are damped: by the end next to nothing is left, and no
    /// release is longer than the documented limit.
    #[test]
    fn dies_away_within_the_limit() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for key in 0..=127 {
            let hz = crate::__hz_of_note(f64::from(key));
            assert!(length(hz) <= MAX_RELEASE, "{key}");
            assert!(length(hz) >= SHORTEST, "{key}");
        }
        for hz in [30.0, 130.0, 523.0, 1500.0] {
            let release = Sound::Release(note(hz, Micros(300_000), 0));
            let samples = renderer.render(&release).unwrap().samples;
            assert_eq!(
                samples.len(),
                samples_for(length(hz), 48_000) as usize,
                "{hz}"
            );
            let rms = |s: &[f32]| {
                let sum: f64 = s.iter().map(|&s| f64::from(s).powi(2)).sum();
                (sum / s.len() as f64).sqrt()
            };
            let (start, end) = (rms(&samples[..2400]), rms(&samples[samples.len() - 2400..]));
            assert!(end < start * 0.01, "{hz}: {start} {end}");
            assert_eq!(samples.last(), Some(&0.0));
            assert!(samples.iter().all(|s| s.is_finite()));
        }
    }
}
