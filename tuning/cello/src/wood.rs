//! What the notes of four strings share by frequency, whichever harmonic of
//! whichever note falls there, is the wood's; what they share by harmonic, the
//! string's. The wood as resonances.

use crate::scales::{Bowed, STRINGS};
use chiff_tune::least_squares::{self, solve};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use std::f64::consts::PI;

/// The wood's curve is fitted at this many points an octave, from [`LOWEST`] to
/// [`HIGHEST`] Hz.
const POINTS: f64 = 48.0;
const LOWEST: f64 = 60.0;
const HIGHEST: f64 = 12_000.0;

/// The highest harmonic taken, in Hz, and how many dB below the note's loudest
/// the weakest is.
const TOP: f64 = 11_500.0;
const WEAKEST: f64 = 72.0;

/// The harmonics a string has a level of its own for; above, only by Hz.
pub const HARMONICS: usize = 16;

/// Where a string has a brightness of its own, in Hz.
pub const BRIGHT: [f64; 4] = [1000.0, 2000.0, 4000.0, 8000.0];

/// How firmly the curve is held smooth, and the strings' levels near 0.
const SMOOTH: f64 = 1.0;
const NEAR_NONE: f64 = 0.5;

/// How firmly the curve of [`another`] cello is held smooth, whose notes are
/// fewer and swing, and how high they reach, in Hz; above, the room is as loud.
const SMOOTHER: f64 = 5.0;
const REACHED: f64 = 7000.0;

/// Between these the resonances follow the curve, in Hz.
const FOLLOWED: (f64, f64) = (80.0, 11_000.0);

/// Up to here a peak of the curve is a resonance, in Hz; above, one every
/// seventh of an octave.
const PEAKS: f64 = 1300.0;

/// The strong resonance around 420 Hz takes two, wherever its peaks are seen.
const STRONG: (f64, f64) = (395.0, 470.0);
const STRONG_PAIR: [f64; 2] = [419.0, 452.0];

/// How sharp a resonance may be, and is taken to be below and above [`PEAKS`].
const QUALITY: (f64, f64) = (6.0, 45.0);
const LIKELY: (f64, f64) = (22.0, 9.0);

/// The wood's curve in dB, and what each string adds.
pub struct Curve {
    /// Its points in Hz and dB.
    pub points: Vec<(f64, f64)>,
    /// Of each string, played mf, the level of its harmonics beside those of one
    /// let slip once a period (1/n), and its brightness at [`BRIGHT`], in dB.
    pub strings: Vec<([f64; HARMONICS], [f64; 4])>,
    /// How far the harmonics lie from it, as an RMS in dB.
    pub off: f64,
}

/// `a` in dB, 1 being 0.
fn db(a: f64) -> f64 {
    20.0 * a.log10()
}

/// The value at `at` of the line through `points`, held beyond its ends.
fn line(points: &[(f64, f64)], at: f64) -> f64 {
    let after = points.partition_point(|p| p.0 <= at);
    match (after.checked_sub(1).map(|i| points[i]), points.get(after)) {
        (Some((from, a)), Some(&(to, b))) => a + (b - a) * (at - from) / (to - from),
        (Some((_, value)), None) | (None, Some(&(_, value))) => value,
        (None, None) => 0.0,
    }
}

/// A level, as shares of what is looked for.
type Row = (Vec<(usize, f64)>, f64);

/// The Hz of a point of the curve.
fn point(k: usize) -> f64 {
    LOWEST * (k as f64 / POINTS).exp2()
}

/// Holds the curve of the first `points` smooth, `firm`ly.
fn hold_smooth(held: &mut [Vec<f64>], points: usize, firm: f64) {
    for k in 1..points - 1 {
        let firm = if point(k) < 90.0 { 4.0 * firm } else { firm };
        let bend = [(k - 1, firm), (k, -2.0 * firm), (k + 1, firm)];
        for (a, x) in bend {
            bend.iter().for_each(|(b, y)| held[a][*b] += x * y);
        }
    }
}

/// What comes nearest to `rows`, held as `held` says, outliers counting less;
/// and how far each lies from it.
fn nearest(rows: &[Row], held: &[Vec<f64>]) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut weights = vec![1.0; rows.len()];
    let (mut found, mut off) = (Vec::new(), Vec::new());
    for _ in 0..8 {
        let (mut normal, mut right) = (held.to_vec(), vec![0.0; held.len()]);
        for ((row, level), weight) in rows.iter().zip(&weights) {
            for &(a, x) in row {
                right[a] += weight * x * level;
                row.iter()
                    .for_each(|(b, y)| normal[a][*b] += weight * x * y);
            }
        }
        found = solve(normal, right)?;
        let missed = |(row, level): &Row| {
            level - row.iter().map(|&(k, share)| share * found[k]).sum::<f64>()
        };
        off = rows.iter().map(missed).collect();
        let weight = |off: &f64| 1.0 / (off.abs() / 3.0).max(1.0);
        weights = off.iter().map(weight).collect();
    }
    Some((found, off))
}

/// The curve of the wood and the strings that together come nearest to
/// `notes`, each note as loud as it may be, outliers counting less.
pub fn curve(notes: &[&Bowed]) -> Option<Curve> {
    let points = ((HIGHEST / LOWEST).log2() * POINTS) as usize + 1;
    let groups = 2 * STRINGS.len();
    let bright = points + groups * HARMONICS;
    let loudness = bright + groups * BRIGHT.len();
    let count = loudness + notes.len();
    let mut rows: Vec<Row> = Vec::new();
    for (i, note) in notes.iter().enumerate() {
        let group = note.string + if note.loud { STRINGS.len() } else { 0 };
        let most = note.levels.iter().copied().fold(f64::MIN, f64::max);
        for (n, &level) in (1..).zip(&note.levels) {
            let hz = n as f64 * note.hz;
            if hz > TOP || level < most - WEAKEST {
                continue;
            }
            let at = (hz / LOWEST).log2() * POINTS;
            let (k, share) = (at as usize, at.fract());
            let mut row = vec![(k, 1.0 - share), (k + 1, share), (loudness + i, 1.0)];
            if n <= HARMONICS {
                row.push((points + group * HARMONICS + n - 1, 1.0));
            }
            // Nothing at 500 Hz, held above 8 kHz.
            let octave = (hz / 500.0).log2().clamp(0.0, 4.0);
            let k = (octave as usize).min(3);
            let share = octave - k as f64;
            let own = bright + group * BRIGHT.len();
            if octave > 0.0 {
                row.push((own + k, share));
                if k > 0 {
                    row.push((own + k - 1, 1.0 - share));
                }
            }
            rows.push((row, level + db(n as f64)));
        }
    }
    let mut held = vec![vec![0.0; count]; count];
    for (k, row) in held.iter_mut().enumerate() {
        // Only the loudness of the whole is free: near none, too.
        row[k] = if (points..loudness).contains(&k) {
            NEAR_NONE * NEAR_NONE
        } else {
            1e-6
        };
    }
    hold_smooth(&mut held, points, SMOOTH);
    let (found, off) = nearest(&rows, &held)?;
    let heard = (0..points).filter(|&k| (100.0..3000.0).contains(&point(k)));
    let heard: Vec<f64> = heard.map(|k| found[k]).collect();
    let mean = heard.iter().sum::<f64>() / heard.len() as f64;
    let string = |s: usize| {
        let own = |n| found[points + s * HARMONICS + n];
        let bright = |k| found[bright + s * BRIGHT.len() + k];
        (std::array::from_fn(own), std::array::from_fn(bright))
    };
    Some(Curve {
        points: (0..points).map(|k| (point(k), found[k] - mean)).collect(),
        strings: (0..STRINGS.len()).map(string).collect(),
        off: (off.iter().map(|x| x * x).sum::<f64>() / off.len() as f64).sqrt(),
    })
}

/// The wood of another cello, of whose `notes` none was played for it, as far as
/// these reach, and beyond as `scales`; its strings are taken to be those of
/// `scales`. And how far the harmonics lie from both, as an RMS in dB.
pub fn another(notes: &[&Bowed], scales: &Curve) -> Option<(Vec<(f64, f64)>, f64)> {
    let points = scales.points.len();
    let mut rows: Vec<Row> = Vec::new();
    for (i, note) in notes.iter().enumerate() {
        let most = note.levels.iter().copied().fold(f64::MIN, f64::max);
        let (harmonics, bright) = &scales.strings[note.string];
        for (n, &level) in (1..).zip(&note.levels) {
            let hz = n as f64 * note.hz;
            if hz > REACHED || level < most - WEAKEST {
                continue;
            }
            let at = (hz / LOWEST).log2() * POINTS;
            let (k, share) = (at as usize, at.fract());
            let octave = (hz / 500.0).log2().clamp(0.0, 4.0);
            let up = (octave as usize).min(3);
            let from = if up == 0 { 0.0 } else { bright[up - 1] };
            let string = harmonics.get(n - 1).copied().unwrap_or(0.0)
                + from
                + (bright[up] - from) * (octave - up as f64);
            rows.push((
                vec![(k, 1.0 - share), (k + 1, share), (points + i, 1.0)],
                level + db(n as f64) - string,
            ));
        }
    }
    let count = points + notes.len();
    let mut held = vec![vec![0.0; count]; count];
    held.iter_mut()
        .enumerate()
        .for_each(|(k, row)| row[k] = 1e-6);
    hold_smooth(&mut held, points, SMOOTHER);
    let (found, off) = nearest(&rows, &held)?;
    let heard = (0..points).filter(|&k| (100.0..3000.0).contains(&point(k)));
    let heard: Vec<f64> = heard.map(|k| found[k]).collect();
    let mean = heard.iter().sum::<f64>() / heard.len() as f64;
    let last = (0..points).rfind(|&k| point(k) < REACHED)?;
    let curve = scales.points.iter().enumerate().map(|(k, &(hz, level))| {
        let beyond = if k > last {
            level - scales.points[last].1
        } else {
            0.0
        };
        (hz, found[k.min(last)] - mean + beyond)
    });
    let missed = off.iter().map(|x| x * x).sum::<f64>() / off.len() as f64;
    Some((curve.collect(), missed.sqrt()))
}

/// A resonance: its Hz, its quality, and what it answers in phase with the
/// string and a quarter of a period off.
pub type Mode = [f64; 4];

/// What `points` answer, each as strong as the curve says and with as little
/// delay as that allows.
fn quickest(points: &[(f64, f64)]) -> Vec<Complex<f64>> {
    const SIZE: usize = 1 << 16;
    const RATE: f64 = 48_000.0;
    let lines: Vec<(f64, f64)> = points.iter().map(|&(hz, level)| (hz.ln(), level)).collect();
    let lowest = points
        .iter()
        .find(|p| p.0 > FOLLOWED.0)
        .map_or(0.0, |p| p.1);
    let level = |k: usize| {
        let hz = k.min(SIZE - k) as f64 * RATE / SIZE as f64;
        if hz < FOLLOWED.0 {
            lowest - 24.0 * (FOLLOWED.0 / hz.max(20.0)).log2()
        } else {
            line(&lines, hz.ln())
        }
    };
    // By the cepstrum: folded forward, it is that of the quickest answer.
    let nepers = 20.0 / std::f64::consts::LN_10;
    let mut buffer: Vec<Complex<f64>> = (0..SIZE)
        .map(|k| Complex::new(level(k) / nepers / SIZE as f64, 0.0))
        .collect();
    let mut planner = FftPlanner::new();
    planner.plan_fft_inverse(SIZE).process(&mut buffer);
    for (k, value) in buffer.iter_mut().enumerate().skip(1) {
        *value *= match k.cmp(&(SIZE / 2)) {
            std::cmp::Ordering::Less => 2.0,
            std::cmp::Ordering::Equal => 1.0,
            std::cmp::Ordering::Greater => 0.0,
        };
    }
    planner.plan_fft_forward(SIZE).process(&mut buffer);
    let answers = points.iter().map(|&(hz, _)| {
        let at = hz * SIZE as f64 / RATE;
        let (k, share) = (at as usize, at.fract());
        buffer[k].exp() * (1.0 - share) + buffer[k + 1].exp() * share
    });
    answers.collect()
}

/// What a resonance at `hz` of `quality` answers at `at` Hz, in phase and a
/// quarter of a period off.
fn answer(hz: f64, quality: f64, at: f64) -> [Complex<f64>; 2] {
    let falls = PI * hz / quality;
    let pole = Complex::new(-falls, 2.0 * PI * hz);
    let s = Complex::new(0.0, 2.0 * PI * at);
    let (a, b) = (1.0 / (s - pole), 1.0 / (s - pole.conj()));
    [(a + b) * falls, Complex::<f64>::i() * (a - b) * falls]
}

/// How strongly `modes` together answer at `at` Hz, in dB.
pub fn gain_at(modes: &[Mode], at: f64) -> f64 {
    let each = modes.iter().map(|&[hz, quality, along, across]| {
        let [a, b] = answer(hz, quality, at);
        a * along + b * across
    });
    db(each.sum::<Complex<f64>>().norm())
}

/// The peaks of `points` that stand out by 1.2 dB, between 80 Hz and
/// [`PEAKS`].
fn peaks(points: &[(f64, f64)]) -> Vec<f64> {
    let level = |i: usize| points[i].1;
    let found = (1..points.len() - 1).filter(|&i| {
        // How far down one must go on either side to climb higher.
        let sides: [&mut dyn Iterator<Item = usize>; 2] =
            [&mut (0..i).rev(), &mut (i + 1..points.len())];
        let base = sides.map(|side| {
            let lower = side.take_while(|&k| level(k) <= level(i));
            lower.map(level).fold(f64::INFINITY, f64::min)
        });
        let top = level(i) > level(i - 1) && level(i) >= level(i + 1);
        top && level(i) - base[0].max(base[1]) >= 1.2
    });
    found
        .map(|i| points[i].0)
        .filter(|hz| (FOLLOWED.0..PEAKS).contains(hz))
        .collect()
}

/// The resonances that together come nearest to the curve `points`, the lowest
/// first.
pub fn modes(points: &[(f64, f64)]) -> Option<Vec<Mode>> {
    let wanted = quickest(points);
    let mut start = peaks(points);
    start.retain(|hz| !(STRONG.0..STRONG.1).contains(hz));
    start.extend(STRONG_PAIR);
    start.extend((0..=21).map(|k| PEAKS * (f64::from(k) / 7.0).exp2()));
    let count = start.len();
    let likely: Vec<f64> = start
        .iter()
        .map(|&hz| if hz < PEAKS { LIKELY.0 } else { LIKELY.1 })
        .collect();
    let followed = |hz: f64| (FOLLOWED.0..=FOLLOWED.1).contains(&hz);
    let weight = |hz: f64| if followed(hz) { 1.0 } else { 0.15 };
    // How strongly each answers, for the pitches and qualities in `x`: solved,
    // as what they answer together is their sum.
    let sizes = |x: &[f64]| {
        let mut normal = vec![vec![0.0; 2 * count]; 2 * count];
        let mut right = vec![0.0; 2 * count];
        for (&(at, _), wanted) in points.iter().zip(&wanted) {
            let weight = weight(at) / wanted.norm();
            let each = (0..count).map(|k| answer(x[k].exp(), x[count + k].exp(), at));
            let pairs: Vec<_> = each.collect();
            let row = |k: usize| pairs[k % count][k / count] * weight;
            let row: Vec<Complex<f64>> = (0..2 * count).map(row).collect();
            let wanted = wanted * weight;
            for (i, a) in row.iter().enumerate() {
                right[i] += a.re * wanted.re + a.im * wanted.im;
                for (sum, b) in normal[i][..=i].iter_mut().zip(&row) {
                    *sum += a.re * b.re + a.im * b.im;
                }
            }
        }
        for (i, row) in normal.iter_mut().enumerate() {
            row[i] += 0.02 * 0.02;
        }
        solve(normal, right)
    };
    let modes = |x: &[f64]| -> Option<Vec<Mode>> {
        let sizes = sizes(x)?;
        let mode = |k: usize| [x[k].exp(), x[count + k].exp(), sizes[k], sizes[count + k]];
        Some((0..count).map(mode).collect())
    };
    let residuals = |x: &[f64]| {
        let Some(modes) = modes(x) else {
            return vec![1e3; points.len() + 2 * count];
        };
        let off = points.iter().zip(&wanted).map(|(&(at, _), wanted)| {
            let off = gain_at(&modes, at) - db(wanted.norm());
            off * weight(at)
        });
        let moved = (0..count).map(|k| 0.5 * (x[k] - start[k].ln()) / 0.03);
        let sharper = (0..count).map(|k| 0.5 * (x[count + k] - likely[k].ln()) / 0.5);
        off.chain(moved).chain(sharper).collect()
    };
    let first: Vec<f64> = start.iter().chain(&likely).map(|x| x.ln()).collect();
    let bounds: Vec<(f64, f64)> = (0..2 * count)
        .map(|k| {
            if k < count {
                (first[k] - 0.05, first[k] + 0.05)
            } else {
                (QUALITY.0.ln(), QUALITY.1.ln())
            }
        })
        .collect();
    let mut found = modes(&least_squares::fit(&first, &bounds, residuals))?;
    found.sort_by(|a, b| a[0].total_cmp(&b[0]));
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two strings through one wood: told apart, and the wood found again.
    #[test]
    fn tells_the_wood_from_the_strings() {
        let wood = |hz: f64| 8.0 * (3.0 * (hz / 100.0).log2()).sin();
        let weak = |string: usize, n: usize| if string == 1 && n == 1 { -8.0 } else { 0.0 };
        let mut notes = Vec::new();
        for string in 0..2 {
            for key in 0..24 {
                let hz = 65.0 * (f64::from(key) / 12.0 + 0.3 * string as f64).exp2();
                let level = |n: usize| {
                    let at = n as f64 * hz;
                    wood(at) + weak(string, n) - db(n as f64) + f64::from(key % 5)
                };
                notes.push(Bowed {
                    loud: false,
                    string,
                    hz,
                    levels: (1..=60).map(level).collect(),
                });
            }
        }
        let found = curve(&notes.iter().collect::<Vec<_>>()).unwrap();
        assert!(found.off < 0.5, "{}", found.off);
        let at = |hz: f64| line(&found.points, hz);
        for (a, b) in [(150.0, 300.0), (400.0, 700.0), (1000.0, 1900.0)] {
            let (heard, true_) = (at(a) - at(b), wood(a) - wood(b));
            assert!((heard - true_).abs() < 1.5, "{a} {b}: {heard} for {true_}");
        }
        let first = found.strings[1].0[0] - found.strings[0].0[0];
        assert!((first + 8.0).abs() < 1.5, "{first}");
    }

    #[test]
    fn answers_as_little_delayed_as_can_be() {
        // One resonance is such an answer already: found again from its levels.
        let mode = [400.0, 5.0, 1.0, 0.0];
        let points: Vec<(f64, f64)> = (0..367)
            .map(|k| 60.0 * (f64::from(k) / 48.0).exp2())
            .map(|hz| (hz, gain_at(&[mode], hz)))
            .collect();
        for (&(hz, level), answer) in points.iter().zip(quickest(&points)) {
            assert!((db(answer.norm()) - level).abs() < 0.1 || hz < 80.0, "{hz}");
        }
        assert_eq!(peaks(&points).len(), 1);
    }
}
