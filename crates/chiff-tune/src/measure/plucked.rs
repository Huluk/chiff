//! Plucked strings left to ring: where the partials of each note lie, how
//! loud each is while it dies away, and what sounds between them. chiff's
//! own notes are measured the same way, so a recipe compares like with
//! like.

use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

use super::audio::Audio;
use super::spectrum::{hann, power_spectrum};
use super::{db, median, parabolic_offset};
use crate::{Result, fail};

/// Seconds after the pluck at which each partial's level is read, each the
/// mean power over a sixth of the time either way.
pub const TIMES: [f64; 12] = [
    0.03, 0.06, 0.1, 0.17, 0.3, 0.5, 0.8, 1.2, 1.8, 2.6, 3.6, 5.0,
];

/// Partials are measured up to here in Hz.
pub const TOP: f64 = 12_000.0;

/// At most this many partials are measured.
pub const MOST: usize = 60;

/// Seconds between two levels of a partial.
const HOP: f64 = 0.005;

/// One partial of a note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Partial {
    /// Where it lies.
    pub hz: f64,
    /// Its level in dB (of a full-scale sine) at each of [`TIMES`]; None
    /// after the recording ends.
    pub levels: Vec<Option<f64>>,
    /// The level halfway to its neighbours at each of [`TIMES`].
    pub between: Vec<Option<f64>>,
    /// Its fall, where it stands clear for long enough.
    pub fall: Option<Fall>,
}

/// How a partial dies away: two parts at once, each falling evenly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    /// The level both start from together, in dB.
    pub from: f64,
    /// Loss of the faster part, per second (of the amplitude).
    pub fast: f64,
    /// Loss of the slower part, per second.
    pub slow: f64,
    /// Where the slower part starts, in dB against both.
    pub rest: f64,
    /// Root mean square of what the two parts leave, in dB: beats.
    pub beats: f64,
}

impl Partial {
    /// Its level at `TIMES[at]`, that of the noise around it where it does
    /// not stand out: left out instead, a recording would seem brighter than
    /// it is.
    pub fn level(&self, at: usize) -> Option<f64> {
        self.levels[at].or(self.between[at])
    }
}

impl Fall {
    /// The loss per second at which it falls by its first 15 dB.
    pub fn loss(&self) -> f64 {
        let slow = 10f64.powf(self.rest.min(0.0) / 10.0);
        let level = |t: f64| {
            let fast = (1.0 - slow) * (-2.0 * self.fast * t).exp();
            10.0 * (fast + slow * (-2.0 * self.slow * t).exp() + 1e-30).log10()
        };
        let (mut low, mut high) = (0.0, 60.0);
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if level(middle) > -15.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        15.0 / 8.686 / low
    }
}

/// One note measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plucked {
    /// The string it is played on, 6 the lowest; 0 unknown.
    pub string: u8,
    /// Its MIDI key.
    pub key: u8,
    /// How strongly, 1 the softest; what it stands for depends on the corpus.
    pub layer: u8,
    /// Its fundamental if its string were not stiff, in Hz.
    pub hz: f64,
    /// Inharmonicity B: partial n lies at n hz √(1 + B n²).
    pub stiffness: f64,
    /// Seconds it lasts in the recording.
    pub seconds: f64,
    /// Its partials, the lowest first.
    pub partials: Vec<Partial>,
}

/// Where a note's pluck lies in `x`: the first sample over a tenth of the
/// loudest.
pub fn onset(x: &[f64]) -> usize {
    let peak = x.iter().fold(0.0f64, |p, v| p.max(v.abs()));
    x.iter().position(|v| v.abs() >= 0.1 * peak).unwrap_or(0)
}

/// The note near `hz` in `channels`, recordings of one note at once, their
/// powers averaged.
pub fn measure(channels: &[Audio], hz: f64) -> Result<Plucked> {
    measure_stiff(channels, hz, 5e-5)
}

/// [`measure`], the string's inharmonicity expected near `stiffness`.
pub fn measure_stiff(channels: &[Audio], hz: f64, stiffness: f64) -> Result<Plucked> {
    let Some(first) = channels.first() else {
        return fail("no channels");
    };
    let rate = f64::from(first.rate);
    let start = channels
        .iter()
        .map(|c| onset(&c.samples))
        .min()
        .unwrap_or(0);
    let xs: Vec<&[f64]> = channels.iter().map(|c| &c.samples[start..]).collect();
    if (xs[0].len() as f64) < 0.35 * rate {
        return fail(format!("a note near {hz:.0} Hz shorter than 0.35 s"));
    }
    let (hz, stiffness) = tuning(&xs, first.rate, hz, stiffness);
    let window = hann((f64::max(0.02, 3.5 / hz) * rate) as usize);
    // The power of a full-scale sine under the window.
    let full = (window.iter().sum::<f64>() / 2.0).powi(2);
    let levels = |at: f64| -> Vec<f64> {
        let hop = (HOP * rate) as usize;
        let turn: Vec<Complex<f64>> = window
            .iter()
            .enumerate()
            .map(|(i, w)| Complex::from_polar(*w, -TAU * at * i as f64 / rate))
            .collect();
        let count = (xs[0].len().saturating_sub(window.len())) / hop + 1;
        (0..count)
            .map(|k| {
                xs.iter()
                    .map(|x| {
                        x[(k * hop).min(x.len())..]
                            .iter()
                            .zip(&turn)
                            .map(|(v, t)| t * v)
                            .sum::<Complex<f64>>()
                            .norm_sqr()
                    })
                    .sum::<f64>()
                    / (xs.len() as f64 * full)
            })
            .collect()
    };
    let lead = window.len() as f64 / rate / 2.0;
    let read = |power: &[f64]| -> Vec<Option<f64>> {
        TIMES
            .iter()
            .map(|t| {
                let index = |t: f64| ((t - lead) / HOP).round().max(0.0) as usize;
                let (from, to) = (index(t * 5.0 / 6.0), index(t * 7.0 / 6.0));
                let part = power.get(from..=to)?;
                Some(db(part.iter().sum::<f64>() / part.len() as f64))
            })
            .collect()
    };
    let place = |n: f64| n * hz * (1.0 + stiffness * n * n).sqrt();
    let mut partials = Vec::new();
    let mut below = levels(0.5 * hz);
    for n in (1..=MOST).map(|n| n as f64) {
        let at = place(n);
        if at > f64::min(TOP, 0.45 * rate) {
            break;
        }
        let power = levels(at);
        let above = levels((at + place(n + 1.0)) / 2.0);
        let between: Vec<f64> = below
            .iter()
            .zip(&above)
            .map(|(a, b)| (a + b) / 2.0)
            .collect();
        partials.push(Partial {
            hz: at,
            levels: read(&power),
            between: read(&between),
            fall: fall(&power, &between, lead),
        });
        below = above;
    }
    Ok(Plucked {
        string: 0,
        key: (69.0 + 12.0 * (hz / 440.0).log2()).round() as u8,
        layer: 0,
        hz,
        stiffness,
        seconds: xs[0].len() as f64 / rate,
        partials,
    })
}

/// The pitch near `hz` and the stiffness that place the partials best, from
/// the spectrum's peaks over the first second.
fn tuning(xs: &[&[f64]], rate: u32, hz: f64, stiffness: f64) -> (f64, f64) {
    let most = f64::max(2e-3, 3.0 * stiffness);
    let from = (0.04 * f64::from(rate)) as isize;
    let size = (xs[0].len() - from as usize).min(rate as usize);
    let padded = (4 * size).next_power_of_two();
    let mut power = vec![0.0; padded / 2 + 1];
    for x in xs {
        for (sum, p) in power.iter_mut().zip(power_spectrum(x, from, size, padded)) {
            *sum += p;
        }
    }
    let bin_hz = f64::from(rate) / padded as f64;
    let peak = |low: f64, high: f64| -> Option<(f64, f64)> {
        let (low, high) = ((low / bin_hz) as usize, (high / bin_hz).ceil() as usize);
        if low < 1 || high + 1 >= power.len() {
            return None;
        }
        let k = (low..=high).max_by(|&a, &b| power[a].total_cmp(&power[b]))?;
        let level = median(&power[low..=high])?;
        let offset = parabolic_offset(db(power[k - 1]), db(power[k]), db(power[k + 1]));
        (k > low && k < high && power[k] > 30.0 * level)
            .then(|| ((k as f64 + offset.clamp(-0.5, 0.5)) * bin_hz, power[k]))
    };
    let (mut f0, mut b) = (hz, stiffness);
    // (f / n)² = f0² + f0² B n²: a line over n².
    let (mut s, mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for n in (1..=40).map(f64::from) {
        let at = n * f0 * (1.0 + b * n * n).sqrt();
        if at > 9000.0 {
            break;
        }
        let reach = if n < 3.0 { 0.035 * at } else { 0.12 * hz };
        let Some((found, _)) = peak(at - reach, at + reach) else {
            continue;
        };
        let (x, y) = (n * n, (found / n).powi(2));
        // A peak's place is known to within a fixed number of Hz.
        let w = n * n;
        s += w;
        sx += w * x;
        sy += w * y;
        sxx += w * x * x;
        sxy += w * x * y;
        if n < 5.0 {
            f0 = (sy / s / (1.0 + b * sx / s)).sqrt();
            continue;
        }
        let spread = s * sxx - sx * sx;
        if spread > 0.0 {
            let slope = (s * sxy - sx * sy) / spread;
            let base = (sy - slope * sx) / s;
            if base > 0.0 {
                f0 = base.sqrt();
                b = (slope / base).clamp(0.0, most);
            }
        }
    }
    (f0, b)
}

/// The two falls that best follow `power`, a level each [`HOP`] from `lead`
/// seconds on, where it stands 8 dB above `between`, down to 45 dB below its
/// loudest.
fn fall(power: &[f64], between: &[f64], lead: f64) -> Option<Fall> {
    // Beats and all, the mean power over a tenth of a second.
    let blur = |x: &[f64]| -> Vec<f64> {
        (0..x.len())
            .map(|k| {
                let half = 10.min(k).min(x.len() - 1 - k);
                let part = &x[k - half..=k + half];
                part.iter().sum::<f64>() / part.len() as f64
            })
            .collect()
    };
    let (raw, power, between) = (power, blur(power), blur(between));
    let top = power.iter().take(60).copied().fold(0.0, f64::max);
    let end = (0..power.len())
        .find(|&k| k > 8 && (power[k] < 6.3 * between[k] || power[k] < 3e-5 * top))
        .unwrap_or(power.len());
    if end < 24 {
        return None;
    }
    let step = (end / 60).max(1);
    let points: Vec<(f64, f64)> = (0..end)
        .step_by(step)
        .map(|k| (lead + k as f64 * HOP, db(power[k])))
        .collect();
    let error = |fast: f64, slow: f64, rest: f64| -> (f64, f64) {
        let share = 10f64.powf(rest / 10.0);
        let shape =
            |t: f64| db((1.0 - share) * (-2.0 * fast * t).exp() + share * (-2.0 * slow * t).exp());
        let from = points.iter().map(|&(t, l)| l - shape(t)).sum::<f64>() / points.len() as f64;
        let sum: f64 = points
            .iter()
            .map(|&(t, l)| (l - shape(t) - from).powi(2))
            .sum();
        (sum / points.len() as f64, from)
    };
    let mut best = (f64::INFINITY, 0.0, 1.0, 1.0, 0.0);
    let mut look = |fast: f64, slow: f64, rest: f64| {
        let (e, from) = error(fast, slow, rest);
        // Two parts only where they tell.
        let e = e + if rest < 0.0 { 0.05 } else { 0.0 };
        if e < best.0 {
            best = (e, from, fast, slow, rest);
        }
    };
    let grid = |i: i32| 0.15 * 1.25f64.powi(i);
    for i in 0..28 {
        look(grid(i), grid(i), 0.0);
        for j in 0..i {
            for rest in [-3.0, -6.0, -10.0, -15.0, -20.0, -27.0, -35.0] {
                look(grid(i), grid(j), rest);
            }
        }
    }
    let mut width = 1.0;
    for _ in 0..5 {
        let (_, _, fast, slow, rest) = best;
        let mut look = |fast: f64, slow: f64, rest: f64| {
            let (e, from) = error(fast, slow, rest);
            let e = e + if rest < 0.0 { 0.05 } else { 0.0 };
            if e < best.0 {
                best = (e, from, fast, slow, rest);
            }
        };
        for i in -2..=2 {
            let f = fast * 1.12f64.powf(width * f64::from(i));
            if rest == 0.0 {
                look(f, f, 0.0);
                continue;
            }
            for j in -2..=2 {
                for k in -2..=2 {
                    let s = slow * 1.12f64.powf(width * f64::from(j));
                    let r = rest + 1.5 * width * f64::from(k);
                    if s <= f && r < -0.5 {
                        look(f, s, r);
                    }
                }
            }
        }
        width *= 0.6;
    }
    let (_, from, fast, slow, rest) = best;
    let share = 10f64.powf(rest / 10.0);
    let left: Vec<f64> = (0..end)
        .map(|k| {
            let t = lead + k as f64 * HOP;
            let shape = (1.0 - share) * (-2.0 * fast * t).exp() + share * (-2.0 * slow * t).exp();
            db(raw[k]) - from - db(shape)
        })
        .collect();
    let beats = (left.iter().map(|v| v * v).sum::<f64>() / left.len() as f64).sqrt();
    Some(Fall {
        from,
        fast,
        slow,
        rest,
        beats,
    })
}

/// The columns of a table of partials.
pub fn columns() -> Vec<String> {
    let mut columns: Vec<String> = "string key layer hz stiffness seconds n partial_hz fall_from \
         fall_fast fall_slow fall_rest beats"
        .split_whitespace()
        .map(String::from)
        .collect();
    for kind in ["level", "between"] {
        columns.extend(TIMES.iter().map(|t| format!("{kind}_{t}")));
    }
    columns
}

/// The table's lines of `notes`, one per partial.
pub fn lines(notes: &[Plucked]) -> Vec<Vec<String>> {
    let cell = |v: &Option<f64>| v.map_or(String::new(), |v| format!("{v:.2}"));
    notes
        .iter()
        .flat_map(|note| {
            note.partials.iter().enumerate().map(move |(i, p)| {
                let mut line = vec![
                    note.string.to_string(),
                    note.key.to_string(),
                    note.layer.to_string(),
                    format!("{:.3}", note.hz),
                    format!("{:.3e}", note.stiffness),
                    format!("{:.2}", note.seconds),
                    (i + 1).to_string(),
                    format!("{:.1}", p.hz),
                ];
                line.extend(match &p.fall {
                    Some(f) => [f.from, f.fast, f.slow, f.rest, f.beats].map(|v| format!("{v:.3}")),
                    None => [const { String::new() }; 5],
                });
                line.extend(p.levels.iter().map(cell));
                line.extend(p.between.iter().map(cell));
                line
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stiff string whose partials fall in two parts reads as it was made.
    #[test]
    fn reads_a_string_as_made() {
        let rate = 48_000u32;
        let (hz, b) = (196.5, 1e-4);
        let samples = (0..3 * rate)
            .map(|i| {
                let t = f64::from(i) / f64::from(rate);
                (1..=10)
                    .map(|n| {
                        let n = f64::from(n);
                        let at = n * hz * (1.0 + b * n * n).sqrt();
                        let fall = 0.97 * (-8.0 * t).exp() + 0.03f64.sqrt() * (-t).exp();
                        0.1 / n * fall * (TAU * at * t + n).sin()
                    })
                    .sum()
            })
            .collect();
        let note = measure(&[Audio { samples, rate }], 196.0).unwrap();
        assert!((note.hz - hz).abs() < 0.05, "{}", note.hz);
        assert!((note.stiffness - b).abs() < 1e-5, "{}", note.stiffness);
        assert_eq!(note.key, 55);
        let first = &note.partials[0];
        let fall = first.fall.unwrap();
        assert!((fall.slow - 1.0).abs() < 0.15, "{fall:?}");
        assert!((fall.fast - 8.0).abs() < 2.5, "{fall:?}");
        let second = note.partials[1].levels[4].unwrap();
        assert!((first.levels[4].unwrap() - second - 6.02).abs() < 0.2);
    }
}
