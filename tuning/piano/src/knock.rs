//! The knock of key, hammer and action: what sounds between the partials of a
//! note as it starts. The partials themselves start abruptly and spill between
//! each other, so that it is the most the knock can be.

use crate::notes::BANDS;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::db;
use chiff_tune::measure::plucked::{Plucked, onset};
use chiff_tune::measure::spectrum::{hann, power_spectrum};

/// The keys of the notes gathered together, from where their partials leave
/// room between them.
pub const REGIONS: [(u8, u8); 3] = [(55, 66), (67, 78), (79, 96)];

/// Above this, in Hz, chiff's knock has died away and what is measured is its
/// partials.
pub const HIGHEST: f64 = 2000.0;

/// How long it is heard, how long before the onset that begins, and the start
/// of the note it is levelled against, in s.
const HEARD: f64 = 0.05;
const BEFORE: f64 = 0.004;
const LOUD: f64 = 0.3;

/// How near a partial, in Hz, nothing is read.
const PARTIAL: f64 = 45.0;

/// The fewest bins a level is read from.
const FEWEST: usize = 5;

/// The level of the knock of `note` in `channels` in each of `BANDS`, in dB of
/// the note's first 0.3 s, none where the partials leave no room; None of
/// notes outside [`REGIONS`].
pub fn measure(channels: &[Audio], note: &Plucked) -> Option<Vec<Option<f64>>> {
    let within = |(low, high): &(u8, u8)| (*low..=*high).contains(&note.key);
    if !REGIONS.iter().any(within) {
        return None;
    }
    let rate = f64::from(channels.first()?.rate);
    let start = channels.iter().map(|c| onset(&c.samples)).min()?;
    let loud = (LOUD * rate) as usize;
    let of = |c: &Audio| -> f64 { c.samples[start..].iter().take(loud).map(|v| v * v).sum() };
    let whole = channels.iter().map(of).sum::<f64>() / loud as f64;

    let size = (HEARD * rate) as usize;
    let padded = (4 * size).next_power_of_two();
    let from = start as isize - (BEFORE * rate) as isize;
    let mut power = vec![0.0; padded / 2 + 1];
    for channel in channels {
        let spectrum = power_spectrum(&channel.samples, from, size, padded);
        for (sum, p) in power.iter_mut().zip(spectrum) {
            *sum += p;
        }
    }
    let window: f64 = hann(size).iter().map(|w| w * w).sum();
    let near = |hz: f64| {
        let partials = (1..)
            .map(|n| f64::from(n) * note.hz * (1.0 + note.stiffness * f64::from(n * n)).sqrt());
        let mut partials = partials.skip_while(|p| *p < hz - PARTIAL);
        partials.next().is_some_and(|p| p <= hz + PARTIAL)
    };
    let level = |middle: f64| {
        let (low, high) = (middle / 2f64.sqrt(), middle * 2f64.sqrt());
        let bins = power.iter().enumerate();
        let bins = bins.map(|(k, p)| (k as f64 * rate / padded as f64, *p));
        let clear = bins.filter(|(hz, _)| (low..high).contains(hz) && !near(*hz));
        let clear: Vec<f64> = clear.map(|(_, p)| p / window).collect();
        let mean = clear.iter().sum::<f64>() / clear.len() as f64;
        (clear.len() >= FEWEST).then(|| db(mean * (high - low) / (rate / 2.0) / whole))
    };
    Some(BANDS.iter().map(|&middle| level(middle)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// White noise under a tone is found at its level, band by band: the mean
    /// over some notes, as one is too short to tell.
    #[test]
    fn hears_noise_between_partials() {
        const NOTES: usize = 24;
        let rate = 44_100u32;
        let hz = 440.0;
        let mut state = 1u64;
        let mut noise = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as f64 / f64::from(1u32 << 30) - 1.0
        };
        let mut note = Plucked {
            string: 0,
            key: 69,
            layer: 1,
            hz,
            stiffness: 0.0,
            seconds: 1.0,
            partials: Vec::new(),
        };
        let mut powers = [0.0; BANDS.len()];
        for _ in 0..NOTES {
            let samples = (0..rate / 2)
                .map(|i| (TAU * hz * f64::from(i) / f64::from(rate)).sin() + 0.1 * noise())
                .collect();
            let levels = measure(&[Audio { samples, rate }], &note).unwrap();
            for (sum, level) in powers.iter_mut().zip(levels) {
                *sum += 10f64.powf(level.unwrap() / 10.0) / NOTES as f64;
            }
        }
        // In the bands near it the tone itself still shows.
        // Uniform noise has a third of its peak's power.
        let whole: f64 = 0.5 + 0.01 / 3.0;
        for (middle, power) in BANDS.iter().zip(powers).skip(4) {
            let band = middle * (2f64.sqrt() - 0.5f64.sqrt());
            let expected = db(0.01 / 3.0 * band / 22_050.0 / whole);
            let level = db(power);
            assert!(
                (level - expected).abs() < 0.8,
                "{middle}: {level} {expected}"
            );
        }
        note.key = 40;
        let samples = vec![0.5; 22_050];
        assert_eq!(measure(&[Audio { samples, rate }], &note), None);
    }
}
