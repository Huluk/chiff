//! The strings and the body that explain the levels at which the partials of
//! many notes start, and how fast the strings' partials fall.

use crate::curve::{Squares, place, read, weight};
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::Plucked;
use chiff_tune::{Error, Result};

/// Where the body is fitted, 12 points to the octave.
pub const POINTS: usize = 87;

/// The Hz the losses of a string are given at.
pub const LOSSES: [f64; 11] = [
    85.0, 130.0, 190.0, 280.0, 500.0, 1000.0, 2000.0, 3000.0, 4500.0, 7000.0, 10000.0,
];

/// The Hz a string's tone is given at; at the first it is 0.
const TONES: [f64; 6] = [300.0, 600.0, 1200.0, 2400.0, 4800.0, 9000.0];

/// The Hz at which a stronger or softer layer differs from the middle one;
/// at the first not at all.
const LAYER: [f64; 8] = [
    300.0, 600.0, 1000.0, 1600.0, 2500.0, 4000.0, 6500.0, 10000.0,
];

/// The keys of the open strings, from the highest string, 1.
const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];

/// The length of the strings in m.
const LENGTH: f64 = 0.65;

/// The column of the levels, 60 ms after the pluck.
const AT: usize = 1;

/// The Hz of the points of the body.
pub fn points() -> Vec<f64> {
    let octaves = (10_000f64 / 70.0).log2() / (POINTS - 1) as f64;
    (0..POINTS)
        .map(|i| 70.0 * 2f64.powf(octaves * i as f64))
        .collect()
}

/// A corpus that shows a guitar's strings and body.
pub struct Source {
    pub corpus: &'static str,
    /// Its layers and which of those that differ in tone each is; none for
    /// the middle one.
    pub layers: &'static [(u8, Option<usize>)],
    /// The places of the pluck tried: how far from the bridge in m, and over
    /// which share of that either way.
    pub plucks: &'static [(f64, f64)],
}

/// What the levels show.
pub struct Tones {
    /// Mean error in dB of the partials that stand clear.
    pub error: f64,
    pub reach: f64,
    pub width: f64,
    /// The body in dB at [`points`], 0 at its strongest.
    pub body: Vec<f64>,
    /// How the strings, from 1, the highest, differ in dB from their mean at
    /// all of [`TONES`] but the first; none of a string not recorded.
    pub strings: [Option<[f64; 5]>; 6],
}

/// Frets up the neck.
fn fret(note: &Plucked) -> f64 {
    f64::from(note.key) - f64::from(OPEN[usize::from(note.string) - 1])
}

/// The level in dB of partial `n` of a string plucked at `share` of its
/// length, averaged over `width` of that either way.
fn plucked_at(n: f64, share: f64, width: f64) -> f64 {
    let (from, to) = ((1.0 - width) * share, (1.0 + width) * share);
    let x = std::f64::consts::TAU * n;
    let power = 0.5 - ((x * to).sin() - (x * from).sin()) / (2.0 * x * (to - from));
    10.0 * power.max(1e-4).log10() - 20.0 * n.log10()
}

/// A partial at its start.
struct Start {
    n: f64,
    hz: f64,
    level: f64,
    /// Whether it stands clear of the noise; else it is at most so loud.
    clear: bool,
}

fn starts(note: &Plucked) -> Vec<Start> {
    let all: Vec<Start> = note
        .partials
        .iter()
        .zip(1..)
        .filter_map(|(p, n)| {
            let level = p.levels[AT]?;
            let clear = p.between[AT].is_some_and(|noise| level > noise + 6.0);
            let from = p.fall.as_ref().map_or(level, |f| f.from);
            Some(Start {
                n: f64::from(n),
                hz: p.hz,
                level: if clear { from } else { level },
                clear,
            })
        })
        .collect();
    let clear = all.iter().filter(|s| s.clear).map(|s| s.level);
    let loudest = clear.reduce(f64::max).unwrap_or(0.0);
    let counts = |s: &Start| s.hz < 9800.0 && (!s.clear || s.level > loudest - 65.0);
    all.into_iter().filter(counts).collect()
}

/// A partial's level without the pluck, and the unknowns it is the sum of.
struct Point {
    at: Vec<(usize, f64)>,
    level: f64,
    clear: bool,
}

/// `source`'s strings and body as `notes` have them.
pub fn tones(notes: &[Plucked], source: &Source) -> Result<Tones> {
    let fits: Vec<Tones> = source
        .plucks
        .iter()
        .map(|&pluck| tones_at(notes, source, pluck))
        .collect::<Result<_>>()?;
    let best = fits
        .into_iter()
        .min_by(|a, b| a.error.total_cmp(&b.error))
        .ok_or_else(|| Error::new(format!("{}: no place to pluck", source.corpus)))?;
    Ok(best)
}

fn tones_at(notes: &[Plucked], source: &Source, (reach, width): (f64, f64)) -> Result<Tones> {
    let body = points();
    let different = source.layers.iter().filter(|l| l.1.is_some()).count();
    let layers = POINTS;
    let strings = layers + different * (LAYER.len() - 1);
    let count = strings + OPEN.len() * (TONES.len() - 1);

    let mut heard: Vec<Vec<Point>> = Vec::new();
    for note in notes {
        let layer = source.layers.iter().find(|l| l.0 == note.layer);
        let layer = layer
            .ok_or_else(|| Error::new(format!("{}: no layer {}", source.corpus, note.layer)))?;
        let share = reach / (LENGTH * 2f64.powf(-fret(note) / 12.0));
        let share = share.clamp(0.02, 0.45);
        let string = usize::from(note.string) - 1;
        let points = starts(note).into_iter().map(|s| {
            let (i, t) = place(&body, s.hz);
            let mut at = vec![(i, 1.0 - t), (i + 1, t)];
            let mut from_zero = |nodes: &[f64], from: usize| {
                let (i, t) = place(nodes, s.hz);
                if i > 0 {
                    at.push((from + i - 1, 1.0 - t));
                }
                at.push((from + i, t));
            };
            if let Some(layer) = layer.1 {
                from_zero(&LAYER, layers + layer * (LAYER.len() - 1));
            }
            from_zero(&TONES, strings + string * (TONES.len() - 1));
            Point {
                at,
                level: s.level - plucked_at(s.n, share, width),
                clear: s.clear,
            }
        });
        heard.push(points.collect());
    }

    let mut smooth = Squares::new(count, 1e-3);
    smooth.unbent(0, POINTS, 0.8);
    for layer in 0..different {
        let from = layers + layer * (LAYER.len() - 1);
        smooth.level(from, LAYER.len() - 1, 2.0);
    }
    for string in 0..OPEN.len() {
        let from = strings + string * (TONES.len() - 1);
        smooth.level(from, TONES.len() - 1, 2.0);
        smooth.hold(from..from + TONES.len() - 1, 1.0);
    }

    let (found, error) = levelled(&heard, &smooth)
        .ok_or_else(|| Error::new(format!("{}: no strings and body", source.corpus)))?;

    let recorded = |string: usize| notes.iter().any(|n| usize::from(n.string) == string + 1);
    let recorded: Vec<usize> = (0..OPEN.len()).filter(|&s| recorded(s)).collect();
    let tone = |string: usize, i: usize| found[strings + string * (TONES.len() - 1) + i];
    let mean = |i: usize| recorded.iter().map(|&s| tone(s, i)).sum::<f64>() / recorded.len() as f64;
    let mean: [f64; 5] = std::array::from_fn(mean);
    let from_zero = [&[0.0], &mean[..]].concat();
    let with_mean = body.iter().zip(&found);
    let mut body: Vec<f64> = with_mean
        .map(|(&hz, r)| r + read(&TONES, &from_zero, hz))
        .collect();
    let top = body.iter().copied().fold(f64::MIN, f64::max);
    body.iter_mut().for_each(|r| *r -= top);
    Ok(Tones {
        error,
        reach,
        width,
        body,
        strings: std::array::from_fn(|s| {
            let own = || std::array::from_fn(|i| tone(s, i) - mean[i]);
            recorded.contains(&s).then(own)
        }),
    })
}

/// The unknowns that explain the points of each note up to a level the note
/// has of its own, and the mean error of the clear ones; an error of more than
/// 6 dB counts less, one below what is only an upper bound not at all.
fn levelled(notes: &[Vec<Point>], smooth: &Squares) -> Option<(Vec<f64>, f64)> {
    let count = smooth.b.len();
    let mut weights: Vec<Vec<f64>> = notes.iter().map(|n| vec![1.0; n.len()]).collect();
    let mut result = None;
    for _ in 0..30 {
        let mut squares = smooth.clone();
        let mut own = Vec::new();
        for (points, weights) in notes.iter().zip(&weights) {
            let mut at = vec![0.0; count];
            let (mut level, mut all) = (0.0, 0.0);
            for (point, &weight) in points.iter().zip(weights) {
                squares.ask(&point.at, point.level, weight);
                point.at.iter().for_each(|&(i, x)| at[i] += weight * x);
                level += weight * point.level;
                all += weight;
            }
            let all = all.max(1e-9);
            let at = at.into_iter().enumerate().filter(|(_, x)| *x != 0.0);
            let at: Vec<(usize, f64)> = at.map(|(i, x)| (i, x / all)).collect();
            squares.ask(&at, level / all, -all);
            own.push((at, level / all));
        }
        let found = chiff_tune::least_squares::solve(squares.a, squares.b)?;
        let sum = |at: &[(usize, f64)]| at.iter().map(|&(i, x)| x * found[i]).sum::<f64>();
        let (mut errors, mut clear) = (0.0, 0);
        for ((points, weights), (at, level)) in notes.iter().zip(&mut weights).zip(&own) {
            let own = level - sum(at);
            for (point, w) in points.iter().zip(weights) {
                let error = point.level - own - sum(&point.at);
                *w = weight(error / 6.0);
                if point.clear {
                    errors += error.abs();
                    clear += 1;
                } else if error > 0.0 {
                    *w = 0.0;
                }
            }
        }
        result = Some((found, errors / f64::from(clear)));
    }
    result
}

/// How much more a partial loses `frets` up the neck than around the ninth
/// fret, as `GuitarString::loss` in chiff's `guitar/kinds.rs`: its logarithm.
fn up_the_neck(frets: f64) -> f64 {
    0.032 * (frets.clamp(0.0, 24.0) - 9.0)
}

/// The loss per second at [`LOSSES`] of each string from 1, the highest:
/// one curve for all and how each differs from it.
pub fn losses(notes: &[Plucked]) -> Result<[[f64; 11]; 6]> {
    let count = LOSSES.len();
    let mut points = Vec::new();
    for note in notes {
        for partial in note.partials.iter().filter(|p| p.hz < 9900.0) {
            let Some(fall) = &partial.fall else { continue };
            let (i, t) = place(&LOSSES, partial.hz);
            let own = usize::from(note.string) * count;
            let both = [0, own].map(|from| [(from + i, 1.0 - t), (from + i + 1, t)]);
            points.push((both.concat(), fall.loss().ln() - up_the_neck(fret(note))));
        }
    }
    let mut smooth = Squares::new(7 * count, 0.0);
    for curve in 0..7 {
        let (hold, unbent) = if curve == 0 { (1e-3, 1.0) } else { (3.0, 8.0) };
        smooth.unbent(curve * count, count, unbent);
        smooth.hold(curve * count..(curve + 1) * count, hold);
    }
    let mut weights = vec![1.0; points.len()];
    let mut found = Vec::new();
    for _ in 0..40 {
        let mut squares = smooth.clone();
        for ((at, value), weight) in points.iter().zip(&weights) {
            squares.ask(at, *value, *weight);
        }
        found = chiff_tune::least_squares::solve(squares.a, squares.b)
            .ok_or_else(|| Error::new("no losses".to_string()))?;
        for ((at, value), w) in points.iter().zip(&mut weights) {
            let sum: f64 = at.iter().map(|&(i, x)| x * found[i]).sum();
            *w = weight((value - sum) / 0.3);
        }
    }
    Ok(std::array::from_fn(|string| {
        std::array::from_fn(|i| (found[i] + found[(string + 1) * count + i]).exp())
    }))
}

/// The inharmonicity of each open string from 1, the highest, the median over
/// its notes; none of a string not recorded.
pub fn stiffness(notes: &[Plucked]) -> [Option<f64>; 6] {
    std::array::from_fn(|string| {
        let own = notes.iter().filter(|n| usize::from(n.string) == string + 1);
        // A string stopped is stiffer by the square of what it is shorter.
        let open = own.map(|n| n.stiffness * 2f64.powf(-fret(n) / 6.0));
        median(&open.collect::<Vec<_>>())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes;
    use chiff::GuitarKind;
    use chiff_tune::measure::plucked::{Fall, Partial};
    use std::collections::BTreeMap;

    /// chiff's own strings are found again in its notes: where they are
    /// plucked and how stiff they are.
    #[test]
    fn finds_chiffs_strings() {
        let guitar = crate::guitar("flat_top:pick");
        let notes: Vec<Plucked> = (40..=80)
            .step_by(2)
            .map(|key| notes::of_chiff(&guitar, key, 0.0).unwrap())
            .collect();
        let own: BTreeMap<String, f64> = chiff::tuning::guitar::constants(GuitarKind::FlatTop)
            .into_iter()
            .collect();
        let source = Source {
            corpus: "chiff",
            layers: &[(2, None)],
            plucks: &[(0.05, 0.2), (0.11, 0.2), (0.2, 0.2)],
        };
        let tones = tones(&notes, &source).unwrap();
        assert_eq!(tones.reach, own["reach"]);
        assert!(tones.error < 2.5, "{} dB", tones.error);
        let stiffness = stiffness(&notes);
        for string in 1..=6 {
            let share = stiffness[string - 1].unwrap() / own[&format!("stiffness.{string}")];
            assert!((share - 1.0).abs() < 0.1, "string {string}: {share}");
        }
    }

    /// Losses that differ from string to string and rise up the neck are found
    /// again.
    #[test]
    fn finds_the_losses() {
        let loss = |string: u8, hz: f64| (hz / 500.0).powf(0.8) * 1.1f64.powi(string.into());
        let notes: Vec<Plucked> = (1..=6)
            .flat_map(|string: u8| (0..=16).map(move |fret: u8| (string, fret)))
            .map(|(string, fret)| {
                let key = OPEN[usize::from(string) - 1] + fret;
                let partial = |n: u32| {
                    let hz = f64::from(n) * notes::hz_of(key);
                    let loss = loss(string, hz) * up_the_neck(fret.into()).exp();
                    let fall = Fall {
                        from: 0.0,
                        fast: loss,
                        slow: loss,
                        rest: 0.0,
                        beats: 0.0,
                    };
                    Partial {
                        hz,
                        levels: Vec::new(),
                        between: Vec::new(),
                        fall: Some(fall),
                    }
                };
                Plucked {
                    string,
                    key,
                    layer: 2,
                    hz: notes::hz_of(key),
                    stiffness: 0.0,
                    seconds: 8.0,
                    partials: (1..=40).map(partial).collect(),
                }
            })
            .collect();
        let found = losses(&notes).unwrap();
        for string in 1..=6 {
            for i in 4..9 {
                let share = found[usize::from(string) - 1][i] / loss(string, LOSSES[i]);
                assert!((share - 1.0).abs() < 0.08, "string {string}, {i}: {share}");
            }
        }
    }
}
