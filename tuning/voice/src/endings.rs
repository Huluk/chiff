//! How a sung phrase dies away at its end, in recordings and in chiff alike.

/// How far below the level held before it the ending is timed, in dB.
pub const DEPTHS: [f64; 3] = [10.0, 20.0, 30.0];

/// The level is measured every 5 ms over 20 ms.
const HOP_S: f64 = 0.005;
const WINDOW_S: f64 = 0.02;

/// The end of a phrase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ending {
    /// How long after the last time it is within 3 dB of the level held before its end it
    /// is last within each of [`DEPTHS`], in ms; `None` where the noise is too near.
    pub falls_ms: [Option<f64>; 3],
    /// How much duller it is 3 dB and 10 dB down than before, in dB: the level of its
    /// slope against its own.
    pub dulls_db: [f64; 2],
}

/// How the last phrase of `samples` at `rate` ends; `None` where it is no phrase held for
/// 0.6 s.
pub fn ending(samples: &[f64], rate: u32) -> Option<Ending> {
    let slope: Vec<f64> = samples.windows(2).map(|s| s[1] - s[0]).collect();
    let (level, slope) = (levels(samples, rate), levels(&slope, rate));
    let mut sorted = level.clone();
    sorted.sort_by(f64::total_cmp);
    let part = |share: f64| sorted.get((sorted.len() as f64 * share) as usize).copied();
    let (floor, loud) = (part(0.03)?, part(0.95)?);
    let end = level.iter().rposition(|&l| l > loud - 20.0)?;
    // Held from 0.6 to 0.2 s before.
    let held = end.checked_sub(120)?..end - 40;
    let before = median(level[held.clone()].to_vec());
    let until = level.len().min(end + 200).min(slope.len());
    let last = |down: f64| level[..until].iter().rposition(|&l| l > before - down);
    let falls = last(3.0)?;
    let after = |down: f64| {
        let clear = before - floor > down + 6.0;
        let at = last(down).filter(|_| clear)?;
        Some((at - falls) as f64 * HOP_S * 1000.0)
    };
    let bright = |at: usize| slope[at] - level[at];
    let before = median(held.map(bright).collect());
    let dulls_db = [before - bright(falls), before - bright(last(10.0)?)];
    Some(Ending {
        falls_ms: DEPTHS.map(after),
        dulls_db,
    })
}

fn levels(samples: &[f64], rate: u32) -> Vec<f64> {
    let over = |seconds: f64| (seconds * f64::from(rate)) as usize;
    samples
        .windows(over(WINDOW_S))
        .step_by(over(HOP_S))
        .map(|w| 10.0 * (w.iter().map(|s| s * s).sum::<f64>() / w.len() as f64 + 1e-12).log10())
        .collect()
}

/// The middle one of `values`, NaN of none.
pub fn median(values: Vec<f64>) -> f64 {
    quantile(values, 0.5)
}

/// The value `share` of the way up `values`, NaN of none.
pub fn quantile(mut values: Vec<f64>, share: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    let at = (values.len().saturating_sub(1)) as f64 * share;
    values.get(at.round() as usize).copied().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_a_fall_of_100_db_a_second() {
        let rate = 22_050;
        let tone = |i: usize| {
            let t = i as f64 / f64::from(rate);
            let down = 100.0 * (t - 1.5).max(0.0);
            (t * 440.0 * std::f64::consts::TAU).sin() * 10f64.powf(-down / 20.0)
        };
        let found = ending(&(0..44_100).map(tone).collect::<Vec<_>>(), rate).unwrap();
        for (ms, expected) in found.falls_ms.iter().zip([70.0, 170.0, 270.0]) {
            assert!((ms.unwrap() - expected).abs() <= 5.0, "{found:?}");
        }
        assert!(found.dulls_db.iter().all(|db| db.abs() < 0.5), "{found:?}");
    }
}
