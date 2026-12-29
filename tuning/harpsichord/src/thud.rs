//! The thud of key and jack at the start of a note: how fast it fades, read
//! below the strings of high notes, where nothing else sounds.

use chiff::{Harpsichord, Instrument, Micros, Note, Renderer, Sound};
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::spectrum::power_spectrum;
use serde::{Deserialize, Serialize};
use std::f64::consts::LN_10;

/// The lowest key measured: its string lies at 523 Hz, clear of
/// [`BAND`] in a spectrum of [`WINDOW`].
pub const LOWEST: u8 = 72;

/// Where the thud is read, in Hz.
const BAND: core::ops::Range<f64> = 60.0..300.0;

/// Seconds of sound a level is of, and from one to the next.
const WINDOW: f64 = 0.046;
const HOP: f64 = 0.005;

/// Seconds from the loudest level on that count: the thud, not the faint
/// tail after it.
const COUNTED: f64 = 0.4;

/// The fade is read between these dB below all that is left to sound.
const FROM: f64 = 2.0;
const TO: f64 = 12.0;

/// The thud of one note.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Thud {
    /// The note's MIDI key.
    pub key: u8,
    /// Seconds in which it falls by 1/e.
    pub fade: f64,
}

impl Thud {
    /// That of the note at `key` in `audio`; None of a low key or where it
    /// does not fall far enough.
    pub fn of(audio: &Audio, key: u8) -> Option<Thud> {
        if key < LOWEST {
            return None;
        }
        let fade = fade(audio)?;
        Some(Thud { key, fade })
    }
}

/// Seconds in which the sound of `audio` within [`BAND`] falls by 1/e, by
/// the energy still to come, which is smoother than the level.
fn fade(audio: &Audio) -> Option<f64> {
    let rate = f64::from(audio.rate);
    let size = (WINDOW * rate) as usize;
    let padded = size.next_power_of_two();
    let bin = |hz: f64| (hz * padded as f64 / rate).round() as usize;
    let begins = {
        let peak = audio.samples.iter().fold(0.0f64, |p, v| p.max(v.abs()));
        audio.samples.iter().position(|v| v.abs() > 0.05 * peak)?
    };
    let counted = (COUNTED / HOP) as usize;
    let powers: Vec<f64> = (0..2 * counted)
        .map(|i| {
            let at = begins as f64 + (i as f64 * HOP - WINDOW) * rate;
            let power = power_spectrum(&audio.samples, at as isize, size, padded);
            power[bin(BAND.start)..=bin(BAND.end)].iter().sum()
        })
        .collect();
    let loudest = (0..counted).max_by(|&a, &b| powers[a].total_cmp(&powers[b]))?;
    let mut left: Vec<f64> = powers[loudest..loudest + counted].to_vec();
    for i in (0..left.len() - 1).rev() {
        left[i] += left[i + 1];
    }
    let falls_by = |below: f64| {
        let level = left[0] * 10f64.powf(-below / 10.0);
        left.iter().position(|&l| l < level)
    };
    let hops = falls_by(TO)?.checked_sub(falls_by(FROM)?)?;
    (hops > 0).then(|| hops as f64 * HOP * 20.0 / LN_10 / (TO - FROM))
}

/// The median fade of `thuds` in ms.
pub fn median_ms<'a>(thuds: impl IntoIterator<Item = &'a Thud>) -> Option<f64> {
    let fades: Vec<f64> = thuds.into_iter().map(|t| 1000.0 * t.fade).collect();
    median(&fades)
}

/// chiff's thuds, of each key from [`LOWEST`] to C6 in a few seeds: each
/// is noise, so one alone reads up to a third off.
pub fn of_chiff() -> Vec<Thud> {
    const RATE: u32 = 48_000;
    let mut renderer = Renderer::new(RATE).expect("48 kHz is a rate chiff renders");
    let mut thuds = Vec::new();
    for key in LOWEST..=84 {
        let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        for seed in 0..5 {
            let instrument = Instrument::Harpsichord(Harpsichord::default());
            let note = Note::new(instrument, hz, Micros::from_millis(1500)).seed(seed);
            let sound = renderer.render(&Sound::Note(note));
            let samples = sound.expect("a key of the harpsichord sounds").samples;
            let audio = Audio {
                samples: samples.iter().map(|&s| f64::from(s)).collect(),
                rate: RATE,
            };
            thuds.extend(Thud::of(&audio, key));
        }
    }
    thuds
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise falling by 1/e in a known time, under a louder string at C5.
    #[test]
    fn a_known_fade_reads_back() {
        for known in [0.05, 0.1] {
            let mut seed = 1u64;
            let thuds: Vec<Thud> = (0..20)
                .filter_map(|_| {
                    let samples = (0..72_000)
                        .map(|i| {
                            let t = f64::from(i) / 48_000.0;
                            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                            let white = (seed >> 33) as f64 / f64::from(1u32 << 30) - 1.0;
                            let string = (std::f64::consts::TAU * 523.25 * t).sin();
                            0.3 * white * (-t / known).exp() + 0.3 * string * (-t).exp()
                        })
                        .collect();
                    let audio = Audio {
                        samples,
                        rate: 48_000,
                    };
                    Thud::of(&audio, 72)
                })
                .collect();
            let read = median_ms(&thuds).unwrap() / 1000.0;
            assert!((read / known - 1.0).abs() < 0.15, "{known}: {read}");
        }
    }
}
