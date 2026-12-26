//! The voice the fit starts from: every formant with its bandwidth, and the
//! pulse, fitted to a group of singers, held towards averages of German long
//! vowels.

use crate::fit::{Heard, Start};
use chiff::tuning::voice::{gain, pulse};

/// Harmonics are compared up to here in Hz, 70 of them at most.
const TOP: f64 = 8000.0;
const COUNT: usize = 70;

/// Quieter than this, in dB against a note's loudest, counts as this loud.
const FLOOR: f64 = -70.0;

/// F1 to F4 of each vowel (20), their bandwidths (4), F5 and its bandwidth,
/// opening and closing, then F6 and F7 with theirs.
type Free = [f64; 32];

/// Averages of German long vowels, men's.
pub const MEN: Start = Start {
    formants: [
        [700.0, 1220.0, 2600.0, 3300.0],
        [390.0, 2300.0, 2800.0, 3400.0],
        [280.0, 2250.0, 2900.0, 3500.0],
        [400.0, 750.0, 2400.0, 3300.0],
        [300.0, 700.0, 2300.0, 3300.0],
    ],
    bandwidths: [80.0, 100.0, 150.0, 250.0],
    higher: [(4200.0, 400.0), (4900.0, 600.0), (6200.0, 800.0)],
    opening: 0.4,
    closing: 0.16,
};

/// The same, women's.
pub const WOMEN: Start = Start {
    formants: [
        [900.0, 1400.0, 2800.0, 3800.0],
        [450.0, 2500.0, 3100.0, 3900.0],
        [330.0, 2750.0, 3300.0, 4000.0],
        [450.0, 850.0, 2800.0, 3800.0],
        [350.0, 800.0, 2700.0, 3800.0],
    ],
    bandwidths: [90.0, 120.0, 180.0, 280.0],
    higher: [(4800.0, 400.0), (5600.0, 700.0), (7000.0, 900.0)],
    opening: 0.45,
    closing: 0.25,
};

/// `spoken` fitted to `notes`; its two highest formants stay.
pub fn fitted(spoken: &Start, notes: &[&Heard]) -> Start {
    let from = free(spoken);
    let mut x = from;
    let mut least = error(&x, &from, notes);
    let mut step = 0.2;
    while step > 0.002 {
        loop {
            let before = least;
            for i in 0..28 {
                for factor in [1.0 + step, 1.0 / (1.0 + step)] {
                    let mut y = x;
                    y[i] *= factor;
                    let there = error(&y, &from, notes);
                    if there < least - 1e-6 {
                        (x, least) = (y, there);
                    }
                }
            }
            if least == before {
                break;
            }
        }
        step /= 2.0;
    }
    Start {
        formants: std::array::from_fn(|v| std::array::from_fn(|k| x[4 * v + k])),
        bandwidths: std::array::from_fn(|k| x[20 + k]),
        higher: [(x[24], x[25]), (x[28], x[29]), (x[30], x[31])],
        opening: x[26],
        closing: x[27],
    }
}

fn free(start: &Start) -> Free {
    let mut x = [0.0; 32];
    let low = start.formants.iter().flatten().chain(&start.bandwidths);
    x.iter_mut().zip(low).for_each(|(x, value)| *x = *value);
    let [f5, f6, f7] = start.higher;
    x[24..].copy_from_slice(&[
        f5.0,
        f5.1,
        start.opening,
        start.closing,
        f6.0,
        f6.1,
        f7.0,
        f7.1,
    ]);
    x
}

fn within(x: &Free) -> bool {
    let rising = x[..20]
        .chunks(4)
        .all(|f| f.is_sorted_by(|a, b| a < b) && f[3] < x[24]);
    let wide = x[20..24].iter().all(|b| *b > 40.0 && *b < 450.0);
    let pulse = x[26] > 0.2 && x[26] < 0.7 && x[27] > 0.04 && x[27] < 0.4;
    rising && wide && x[25] > 50.0 && x[25] < 500.0 && pulse && x[26] + x[27] < 0.9 && x[24] < x[28]
}

/// How far `x` lies from `notes` in dB, with a penalty for how far it lies
/// `from` where it started.
fn error(x: &Free, from: &Free, notes: &[&Heard]) -> f64 {
    if !within(x) {
        return f64::INFINITY;
    }
    let source = pulse(COUNT, x[26], x[27]);
    let (mut sum, mut weights) = (0.0, 0.0);
    for note in notes {
        let own = &x[4 * note.vowel..][..4];
        let mut formants: Vec<(f64, f64)> =
            own.iter().copied().zip(x[20..24].iter().copied()).collect();
        formants[0].0 = own[0].max(1.1 * note.f0);
        formants.extend([(x[24], x[25]), (x[28], x[29]), (x[30], x[31])]);
        let harmonics = source.iter().zip(&note.harmonics).zip(1..);
        let levels: Vec<(f64, f64)> = harmonics
            .map(|((amplitude, level), n)| (f64::from(n) * note.f0, amplitude, level))
            .take_while(|(hz, ..)| *hz < TOP)
            .filter_map(|(hz, amplitude, level)| {
                let sung = 20.0 * (amplitude * gain(hz, &formants)).log10();
                Some((sung, level.as_ref()?.max(FLOOR)))
            })
            .collect();
        let loudest = levels
            .iter()
            .map(|(sung, _)| *sung)
            .fold(f64::MIN, f64::max);
        let apart = |(sung, level): &(f64, f64)| level - (sung - loudest).max(FLOOR);
        let louder = levels.iter().map(apart).sum::<f64>() / levels.len() as f64;
        for pair in &levels {
            let weight = ((pair.1 + 70.0) / 40.0).clamp(0.25, 1.0);
            sum += weight * (apart(pair) - louder).powi(2);
            weights += weight;
        }
    }
    let away = (0..24).map(|i| {
        let sigma = match i {
            20.. => 0.7,
            i if i % 4 < 2 => 0.15,
            _ => 0.1,
        };
        ((x[i] / from[i]).ln() / sigma).powi(2)
    });
    (sum / weights + away.sum::<f64>()).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes that `voice` would sing, fitted from `MEN`.
    #[test]
    fn finds_the_upper_formants_and_stays_near_speech() {
        let mut voice = MEN;
        for formants in &mut voice.formants {
            formants[2] *= 0.95;
            formants[3] *= 1.04;
        }
        voice.higher[0].0 = 4500.0;
        let sung = |vowel: usize, f0: f64| {
            let source = pulse(COUNT, voice.opening, voice.closing);
            let mut formants: Vec<(f64, f64)> = voice.formants[vowel]
                .into_iter()
                .zip(voice.bandwidths)
                .collect();
            formants.extend(voice.higher);
            let harmonics = source.iter().zip(1..).map(|(amplitude, n)| {
                let level = amplitude * gain(f64::from(n) * f0, &formants);
                Some(20.0 * level.log10())
            });
            let mut harmonics: Vec<Option<f64>> = harmonics.collect();
            let loudest = harmonics.iter().flatten().fold(f64::MIN, |a, b| a.max(*b));
            harmonics.iter_mut().flatten().for_each(|db| *db -= loudest);
            Heard {
                vowel,
                f0,
                harmonics,
            }
        };
        let notes: Vec<Heard> = (0..5)
            .flat_map(|vowel| [98.0, 123.0, 165.0].map(|f0| sung(vowel, f0)))
            .collect();
        let found = fitted(&MEN, &notes.iter().collect::<Vec<_>>());
        for (found, voice) in found.formants.iter().zip(voice.formants) {
            for (found, voice) in found.iter().zip(voice) {
                assert!((found / voice - 1.0).abs() < 0.04, "{found} for {voice}");
            }
        }
        assert!((found.higher[0].0 / 4500.0 - 1.0).abs() < 0.04);
    }
}
