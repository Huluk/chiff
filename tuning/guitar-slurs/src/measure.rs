//! Slurs found in a recording and their partials: which key sounds when,
//! where a finger changes it, and how strong each partial is before and
//! after.

use chiff_tune::measure::spectrum::hann;
use chiff_tune::measure::{db, median};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The rate recordings are measured at.
pub const RATE: u32 = 48_000;
const SECOND: f64 = RATE as f64;

/// The keys are followed in windows of this many samples, a step apart.
const WINDOW: usize = 2880;
const STEP: usize = 240;
const PADDED: usize = 16_384;

/// The highest partial measured, in Hz and by number.
const HIGHEST: f64 = 9000.0;
const PARTIALS: u32 = 60;

/// A partial: its level, and that half way to the next one, in dB.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Partial {
    pub hz: f64,
    pub level: f64,
    pub beside: f64,
}

/// A string plucked at one key and slurred to another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slurred {
    pub from: u8,
    pub to: u8,
    /// Its pluck in the recording, in s, and the slur after that.
    pub pluck: f64,
    pub after: f64,
    /// Just after the pluck, just before the slur and just after it.
    pub plucked: Vec<Partial>,
    pub before: Vec<Partial>,
    pub slurred: Vec<Partial>,
}

pub fn hz_of(key: f64) -> f64 {
    440.0 * 2f64.powf((key - 69.0) / 12.0)
}

/// How well each of `keys` explains each window of `x`: the root of its
/// partials' amplitudes against that between them.
fn likeness(x: &[f64], keys: &[u8]) -> Vec<Vec<f64>> {
    let window = hann(WINDOW);
    let fft = FftPlanner::new().plan_fft_forward(PADDED);
    let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
    let mut buffer = vec![Complex::default(); PADDED];
    let bin = |hz: f64| hz * PADDED as f64 / SECOND;
    x.windows(WINDOW)
        .step_by(STEP)
        .map(|part| {
            buffer.fill(Complex::default());
            for (slot, (v, w)) in buffer.iter_mut().zip(part.iter().zip(&window)) {
                slot.re = v * w;
            }
            fft.process_with_scratch(&mut buffer, &mut scratch);
            let root = |k: usize| buffer[k].norm().sqrt();
            let of = |&key: &u8| {
                let partials = (1..=6).map(f64::from).map_while(|n| {
                    let at = bin(n * hz_of(key.into()));
                    let around = ((at * 0.012) as usize).max(1);
                    let (from, to) = (at as usize - around, at as usize + around);
                    let beside = bin((n + 0.5) * hz_of(key.into())) as usize;
                    (to < PADDED / 2).then(|| {
                        let peak = (from..=to).map(root).fold(0.0, f64::max);
                        let floor = (beside - 1..=beside + 1).map(root).sum::<f64>() / 3.0;
                        (peak - floor) / n.sqrt()
                    })
                });
                partials.sum()
            };
            keys.iter().map(of).collect()
        })
        .collect()
}

/// The likeliest key of each window, by its place, where a change costs
/// `change` (Viterbi).
fn path(likeness: &[Vec<f64>], change: f64) -> Vec<usize> {
    let Some((first, rest)) = likeness.split_first() else {
        return Vec::new();
    };
    let most = |sums: &[f64]| {
        let places = (0..sums.len()).max_by(|&a, &b| sums[a].total_cmp(&sums[b]));
        places.unwrap_or(0)
    };
    let mut sums = first.clone();
    let mut back = Vec::new();
    for window in rest {
        let best = most(&sums);
        let changed = sums[best] - change;
        let from: Vec<usize> = (0..sums.len())
            .map(|k| if sums[k] >= changed { k } else { best })
            .collect();
        for (sum, own) in sums.iter_mut().zip(window) {
            *sum = sum.max(changed) + own;
        }
        back.push(from);
    }
    let mut path = vec![most(&sums)];
    for from in back.iter().rev() {
        path.push(from[path[path.len() - 1]]);
    }
    path.reverse();
    path
}

/// The middle of window `i` in s.
fn time(i: usize) -> f64 {
    (i * STEP + WINDOW / 2) as f64 / SECOND
}

/// Where `x` rises the most steeply between `from` and `to` s, high-passed,
/// and by how many dB, to 2 ms.
fn onset(x: &[f64], from: f64, to: f64) -> (f64, f64) {
    const SLICE: usize = 96;
    let from = from.max(0.0);
    let range = (from * SECOND) as usize..((to * SECOND) as usize).min(x.len());
    let part = x.get(range).unwrap_or(&[]);
    let high: Vec<f64> = part.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect();
    let levels: Vec<f64> = high
        .as_chunks::<SLICE>()
        .0
        .iter()
        .map(|s| db(s.iter().map(|v| v * v).sum::<f64>() / SLICE as f64 + 1e-14))
        .collect();
    let rises = (3..levels.len()).map(|i| {
        let next = &levels[i..(i + 3).min(levels.len())];
        let peak = next.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b));
        let before = median(&levels[i.saturating_sub(8)..i]).unwrap_or(0.0);
        (i, peak - before)
    });
    let steepest = rises.max_by(|a, b| a.1.total_cmp(&b.1));
    steepest.map_or((from, 0.0), |(i, rise)| {
        (from + (i * SLICE) as f64 / SECOND, rise)
    })
}

/// The pitch near `key` that sounds for `length` s from `at` s on, and its
/// inharmonicity.
fn tuned(x: &[f64], at: f64, key: u8, length: f64) -> (f64, f64) {
    const LONG: usize = 1 << 17;
    let usual = (hz_of(key.into()), 6e-5);
    let from = (at * SECOND) as usize;
    let to = (from + (length * SECOND) as usize).min(x.len());
    let Some(part) = x.get(from..to).filter(|p| p.len() as f64 >= 0.05 * SECOND) else {
        return usual;
    };
    let mut spectrum = vec![Complex::default(); LONG];
    for (slot, (v, w)) in spectrum.iter_mut().zip(part.iter().zip(hann(part.len()))) {
        slot.re = v * w;
    }
    FftPlanner::new()
        .plan_fft_forward(LONG)
        .process(&mut spectrum);
    let bin = |hz: f64| (hz * LONG as f64 / SECOND) as usize;
    let (mut f0, b) = usual;
    let mut peaks = Vec::new();
    for n in (1..16).map(f64::from) {
        let hz = n * f0 * (1.0 + b * n * n).sqrt();
        let around = hz * if n < 3.0 { 0.03 } else { 0.012 };
        let (low, high) = (bin(hz - around), bin(hz + around));
        if high >= LONG / 2 {
            break;
        }
        let peak =
            (low..=high).max_by(|&i, &j| spectrum[i].norm_sqr().total_cmp(&spectrum[j].norm_sqr()));
        let Some(peak) = peak.filter(|&k| k > low && k < high) else {
            continue;
        };
        let square = (peak as f64 * SECOND / LONG as f64 / n).powi(2);
        peaks.push((n * n, square, spectrum[peak].norm() * n * n));
        if n < 3.0 {
            f0 = (square / (1.0 + b * n * n)).sqrt();
        }
    }
    if peaks.len() < 4 {
        return (f0, b);
    }
    // The line through the squares, whose slope is the inharmonicity.
    let sum = |f: &dyn Fn(&(f64, f64, f64)) -> f64| peaks.iter().map(f).sum::<f64>();
    let all = sum(&|p| p.2);
    let (mx, my) = (sum(&|p| p.2 * p.0) / all, sum(&|p| p.2 * p.1) / all);
    let slope = sum(&|p| p.2 * (p.0 - mx) * (p.1 - my)) / sum(&|p| p.2 * (p.0 - mx).powi(2));
    let start = (my - slope * mx).max(1.0);
    let (hz, stiff) = (start.sqrt(), slope / start);
    let off = 1200.0 * (hz / usual.0).log2();
    if (0.0..2e-3).contains(&stiff) && off.abs() <= 80.0 {
        (hz, stiff)
    } else {
        (f0, b)
    }
}

/// How long a string at `hz` is listened to for its partials, in s.
fn listened(hz: f64) -> f64 {
    (3.5 / hz).max(0.04)
}

/// The partials of a string at `hz` of inharmonicity `b` from `at` s on.
fn partials(x: &[f64], at: f64, (hz, b): (f64, f64)) -> Option<Vec<Partial>> {
    let from = usize::try_from((at * SECOND) as i64).ok()?;
    let part = x.get(from..from + (listened(hz) * SECOND) as usize)?;
    let window = hann(part.len());
    let scale = window.iter().sum::<f64>() / 2.0;
    let windowed: Vec<f64> = part
        .iter()
        .zip(window)
        .map(|(v, w)| v * w / scale)
        .collect();
    let power = |hz: f64| {
        let turn = Complex::from_polar(1.0, -2.0 * PI * hz / SECOND);
        let mut at = Complex::new(1.0, 0.0);
        let mut sum = Complex::new(0.0, 0.0);
        for v in &windowed {
            sum += at * v;
            at *= turn;
        }
        sum.norm_sqr()
    };
    let nth = |n: f64| n * hz * (1.0 + b * n * n).sqrt();
    let all = (1..=PARTIALS).map(f64::from).map_while(|n| {
        let hz = nth(n);
        let around = [-0.004, -0.002, 0.0, 0.002, 0.004].map(|d| 1.0 + d / n.sqrt());
        (hz <= HIGHEST).then(|| Partial {
            hz,
            level: db(around
                .map(|d| power(hz * d))
                .into_iter()
                .fold(1e-18, f64::max)),
            beside: db(power(nth(n + 0.5)) + 1e-18),
        })
    });
    Some(all.collect())
}

/// The slur between `from` and `to`, plucked at `pluck` and slurred at
/// `slur` s.
pub fn slurred(x: &[f64], from: u8, to: u8, pluck: f64, slur: f64) -> Option<Slurred> {
    let after = slur - pluck;
    let old = tuned(x, pluck + 0.02, from, (after - 0.03).min(0.3));
    let new = tuned(x, slur + 0.02, to, 0.18);
    Some(Slurred {
        from,
        to,
        pluck,
        after,
        plucked: partials(x, pluck + 0.008, old)?,
        before: partials(x, slur - listened(old.0) - 0.004, old)?,
        slurred: partials(x, slur + 0.008, new)?,
    })
}

/// Root mean square of `x` over 50 ms around each window's start.
fn loudness(x: &[f64]) -> Vec<f64> {
    let half = 1200;
    let mut sums = vec![0.0];
    for v in x {
        sums.push(sums[sums.len() - 1] + v * v);
    }
    let at = (0..x.len()).step_by(STEP);
    at.map(|i| {
        let (from, to) = (i.saturating_sub(half), (i + half).min(x.len()));
        ((sums[to] - sums[from]) / (2 * half) as f64)
            .max(0.0)
            .sqrt()
    })
    .collect()
}

/// The one slur of a recording of the string open at `open` that starts
/// with its pluck.
pub fn one(x: &[f64], open: u8) -> Option<Slurred> {
    let peak = x.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    let start = x.iter().position(|v| v.abs() > 0.1 * peak)? as f64 / SECOND - 0.002;
    let keys: Vec<u8> = (open..open + 25).collect();
    let likeness = likeness(x, &keys);
    let loud = loudness(x);
    let loudest = loud.iter().fold(0.0, |m: f64, &v| m.max(v));
    let first = (start * SECOND / STEP as f64) as usize + 3;
    let last = loud.iter().rposition(|&v| v > 0.02 * loudest)?;
    let last = last.saturating_sub(6).min(likeness.len()).min(first + 300);
    let own: Vec<Vec<f64>> = likeness
        .get(first..last)?
        .iter()
        .map(|keys| {
            let most = keys.iter().fold(1e-9, |m: f64, &v| m.max(v));
            keys.iter().map(|v| v / most).collect()
        })
        .collect();
    let path = path(&own, 3.0);
    let mut held = Vec::new();
    let mut from = 0;
    for same in path.chunk_by(|a, b| a == b) {
        if same.len() >= 10 {
            held.push((keys[same[0]], from));
        }
        from += same.len();
    }
    let [(before, _), (after, at), ..] = held[..] else {
        return None;
    };
    let at = time(at + first);
    let (slur, _) = onset(x, at - 0.06, at + 0.05);
    slurred(x, before, after, start, slur)
}

/// The hammer-ons, a semitone each, of a recording of one of them after
/// another up the string open at `open`.
pub fn hammered(x: &[f64], open: u8) -> Vec<Slurred> {
    let keys: Vec<u8> = (open - 1..open + 22).collect();
    let likeness = likeness(x, &keys);
    let most = |keys: &Vec<f64>| keys.iter().fold(f64::NEG_INFINITY, |m, &v| m.max(v));
    let mut strongest: Vec<f64> = likeness.iter().map(most).collect();
    strongest.sort_by(f64::total_cmp);
    let Some(&usual) = strongest.get(strongest.len() * 7 / 10) else {
        return Vec::new();
    };
    // What sounds between the notes tells no key.
    let own: Vec<Vec<f64>> = likeness
        .iter()
        .map(|keys| {
            let most = most(keys) + 0.15 * usual;
            keys.iter().map(|v| v / most).collect()
        })
        .collect();
    let path = path(&own, 2.0);
    let changes: Vec<usize> = (1..path.len())
        .filter(|&i| path[i] != path[i - 1])
        .collect();
    let mut found = Vec::new();
    for (j, &i) in changes.iter().enumerate() {
        if path[i] != path[i - 1] + 1 {
            continue;
        }
        let (slur, _) = onset(x, time(i) - 0.05, time(i) + 0.05);
        let since = j.checked_sub(1).map_or(0.0, |j| time(changes[j]) - 0.08);
        let (pluck, rise) = onset(x, since.max(slur - 1.2), slur - 0.08);
        if slur - pluck < 0.09 || rise < 8.0 {
            continue;
        }
        found.extend(slurred(x, keys[path[i - 1]], keys[path[i]], pluck, slur));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string plucked at 0.2 s and 0.6 s later at `to`, its partials as
    /// strong again as `share` of a pluck.
    fn played(from: u8, to: u8, share: f64) -> Vec<f64> {
        (0..2 * RATE as usize)
            .map(|i| {
                let t = i as f64 / SECOND - 0.2;
                let (key, level, t) = match t {
                    t if t < 0.0 => return 0.0,
                    t if t < 0.6 => (from, 1.0, t),
                    t => (to, share, t - 0.6),
                };
                (1..=20)
                    .map(|n| {
                        let n = f64::from(n);
                        let turn = 2.0 * PI * n * hz_of(key.into()) * t;
                        level * 0.1 / n * (-(1.0 + 0.2 * n) * t).exp() * turn.sin()
                    })
                    .sum()
            })
            .collect()
    }

    #[test]
    fn finds_a_slur() {
        for (from, to) in [(45, 47), (52, 51)] {
            let found = one(&played(from, to, 0.5), 45).unwrap();
            assert_eq!((found.from, found.to), (from, to));
            assert!((found.after - 0.6).abs() < 0.02, "{}", found.after);
            for (n, (plucked, slurred)) in found
                .plucked
                .iter()
                .zip(&found.slurred)
                .take(12)
                .enumerate()
            {
                let softer = plucked.level - slurred.level;
                assert!((softer - 6.0).abs() < 1.5, "{from} partial {n}: {softer}");
            }
        }
        let found = hammered(&played(45, 46, 0.5), 45);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].from, found[0].to), (45, 46));
    }
}
