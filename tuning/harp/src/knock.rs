//! The knock of the folk harp's body: what sounds between the partials.

use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::plucked::onset;
use chiff_tune::measure::spectrum::{hann, power_spectrum};
use chiff_tune::measure::{db, median};
use serde::{Deserialize, Serialize};

use crate::notes::hz_of;

/// The notes that leave room between their partials: from F♯4 up.
const LOWEST: u8 = 66;

/// Up to how many Hz the knock is looked at.
const TOP: usize = 1300;

/// How near a partial, in Hz, nothing is read.
const PARTIAL: f64 = 22.0;

/// How long a spectrum is heard, and when the second begins, in s.
const HEARD: f64 = 0.2;
const LATER: f64 = 0.12;

/// How far a resonance stands out, in dB, and how far on either side nothing
/// is louder, in Hz.
const CLEAR: f64 = 2.5;
const REACH: usize = 10;

/// What sounds between a note's partials, at each Hz below [`TOP`], in dB of
/// the note's first 0.3 s; none near a partial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Between {
    /// From the pluck on.
    pub first: Vec<Option<f64>>,
    /// From [`LATER`] on.
    pub later: Vec<Option<f64>>,
}

/// A resonance of the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mode {
    /// Where it lies.
    pub hz: f64,
    /// How loud it is, in dB of the note.
    pub level: f64,
    /// Its time to 1/e, in s.
    pub falls: f64,
}

/// What sounds between the partials of the note on `key` in `channels`; none
/// of notes too low.
pub fn measure(channels: &[Audio], key: u8) -> Option<Between> {
    if key < LOWEST {
        return None;
    }
    let rate = f64::from(channels[0].rate);
    let f0 = hz_of(key);
    let start = channels.iter().map(|c| onset(&c.samples)).min()?;
    let of = |c: &Audio| -> f64 {
        let x = &c.samples[start..];
        x.iter().take((0.3 * rate) as usize).map(|v| v * v).sum()
    };
    let whole: f64 = channels.iter().map(of).sum();
    let size = (HEARD * rate) as usize;
    let padded = (4 * size).next_power_of_two();
    let window: f64 = hann(size).iter().map(|w| w * w).sum::<f64>() / size as f64;
    let from = |seconds: f64| {
        let at = (start + (seconds * rate) as usize) as isize;
        let spectra = channels
            .iter()
            .map(|c| power_spectrum(&c.samples, at, size, padded));
        let spectra: Vec<Vec<f64>> = spectra.collect();
        let level = |hz: usize| {
            let hz = hz as f64;
            let partial = (hz / f0).round().max(1.0) * f0;
            let bin = (hz * padded as f64 / rate).round() as usize;
            let power: f64 = spectra.iter().map(|s| s[bin]).sum::<f64>() * 2.0 / padded as f64;
            ((hz - partial).abs() >= PARTIAL).then(|| db(power / window / whole))
        };
        (0..TOP).map(level).collect()
    };
    Some(Between {
        first: from(0.0),
        later: from(LATER),
    })
}

/// The medians of `notes` at each Hz, from the pluck on and from [`LATER`] on.
fn medians(notes: &[&Between]) -> (Vec<f64>, Vec<f64>) {
    let of = |read: fn(&Between) -> &Vec<Option<f64>>| {
        let at = |hz: usize| {
            let values: Vec<f64> = notes.iter().filter_map(|n| read(n)[hz]).collect();
            median(&values).unwrap_or(f64::NEG_INFINITY)
        };
        (0..TOP).map(at).collect()
    };
    (of(|n| &n.first), of(|n| &n.later))
}

/// The resonances that `notes` share: where their median stands out.
pub fn modes(notes: &[&Between]) -> Vec<Mode> {
    let (first, later) = medians(notes);
    // How deep it falls on one side before it rises above `hz`.
    let depth = |side: &mut dyn Iterator<Item = usize>, hz: usize| {
        let until = side.take_while(|&i| first[i] <= first[hz]);
        first[hz] - until.map(|i| first[i]).fold(first[hz], f64::min)
    };
    (50..TOP - REACH)
        .filter(|&hz| (hz - REACH..=hz + REACH).all(|i| first[i] <= first[hz]))
        .filter(|&hz| {
            let below = depth(&mut (50..hz).rev(), hz);
            let above = depth(&mut (hz + 1..TOP), hz);
            below.min(above) >= CLEAR
        })
        .map(|hz| Mode {
            hz: hz as f64,
            level: first[hz],
            falls: LATER * 8.686 / (first[hz] - later[hz]).max(0.1),
        })
        .collect()
}

/// How loud `notes` are between their partials, in dB of the note: their
/// median, summed from 140 to 1100 Hz.
pub fn level(notes: &[&Between]) -> f64 {
    let (first, _) = medians(notes);
    let powers = first[140..1100].iter().map(|l| 10f64.powf(l / 10.0));
    db(powers.sum())
}
