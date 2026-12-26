//! The tables fitted to songs: those under which the chords written are likeliest.

use std::fmt::Arguments;
use std::thread;

use chiff::arrange::tuning::{ByKind, OfKey, OfMode, Place, Sung, Tables, chain_by_ear, is_used};
use chiff::arrange::{Key, Mode};
use chiff_tune::Result;
use chiff_tune::inputs::Inputs;

use crate::songs::Song;

pub const KINDS: [&str; 4] = ["lieder", "folk", "popular", "hymn"];

/// How strongly the numbers are held near 0: half this times the square of each.
#[derive(Clone)]
pub struct Prior {
    /// How much a song of each kind counts.
    pub weights: Vec<(String, f64)>,
    /// How much a song from PDMX counts, times the weight of its kind.
    pub pdmx: f64,
    pub notes: f64,
    pub steps: f64,
    pub chords: f64,
    pub key: f64,
}

impl Prior {
    /// How much `song` counts in the fit.
    pub fn weight(&self, song: &Song) -> f64 {
        let of_kind = self.weights.iter().find(|(kind, _)| *kind == song.kind);
        let of_source = if song.is_pdmx { self.pdmx } else { 1.0 };
        of_kind.map_or(0.0, |(_, weight)| *weight) * of_source
    }

    pub fn of(inputs: &Inputs) -> Result<Prior> {
        let limit = |name: &str| inputs.limit(name)?.number();
        let weight = |kind: &&str| Ok((kind.to_string(), limit(kind)?));
        Ok(Prior {
            weights: KINDS.iter().map(weight).collect::<Result<_>>()?,
            pdmx: limit("pdmx")?,
            notes: limit("notes")?,
            steps: limit("steps")?,
            chords: limit("chords")?,
            key: limit("key")?,
        })
    }
}

/// `each` of `items` on half the cores, in their order.
pub fn all<T: Sync, U: Send>(items: &[T], each: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let cores = thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    let size = items.len().div_ceil(cores).max(1);
    let each = &each;
    thread::scope(|scope| {
        let of_part = |part: &[T]| part.iter().map(each).collect::<Vec<U>>();
        let start = |part| scope.spawn(move || of_part(part));
        let parts: Vec<_> = items.chunks(size).map(start).collect();
        let done = parts.into_iter().map(|part| part.join());
        done.flat_map(|part| part.expect("no thread panics"))
            .collect()
    })
}

pub fn empty() -> Tables {
    let none = [[0.0; 12]; 3];
    let of_mode = OfMode {
        often: none,
        first: none,
        last: none,
        degrees: [[[0.0; 12]; 12]; 3],
    };
    Tables {
        sounds: none,
        last: none,
        before: none,
        after: none,
        steps: [[none; 3]; 2],
        rest: 0.0,
        major: of_mode.clone(),
        minor: of_mode,
        by_ear: 0.0,
        key: OfKey {
            minor: 0.0,
            sounds: [[0.0; 12]; 2],
            last: [[0.0; 12]; 2],
        },
    }
}

const TRIADS: [&str; 3] = ["major", "minor", "diminished"];

/// The numbers of `tables` with their names.
pub fn numbers(tables: &mut Tables) -> Vec<(String, &mut f64)> {
    let mut all = Vec::new();
    each(tables, |name, number| all.push((name.to_string(), number)));
    all
}

/// Gives `take` each number as [`numbers`] does, its name not yet written out.
fn each<'a>(tables: &'a mut Tables, mut take: impl FnMut(Arguments, &'a mut f64)) {
    fn table<'a>(
        take: &mut impl FnMut(Arguments, &'a mut f64),
        name: Arguments,
        rows: &'a mut [[f64; 12]],
    ) {
        for (row, kind) in rows.iter_mut().zip(TRIADS) {
            for (above, x) in row.iter_mut().enumerate() {
                take(format_args!("{name}.{kind}.{above}"), x);
            }
        }
    }
    let to = &mut take;
    table(to, format_args!("notes.sounds"), &mut tables.sounds);
    table(to, format_args!("notes.last"), &mut tables.last);
    table(to, format_args!("notes.before"), &mut tables.before);
    table(to, format_args!("notes.after"), &mut tables.after);
    for (half, steps) in ["bar", "middle"].iter().zip(&mut tables.steps) {
        for (from, rows) in TRIADS.iter().zip(steps) {
            table(to, format_args!("steps.{half}.{from}"), rows);
        }
    }
    to(format_args!("steps.rest"), &mut tables.rest);
    for (name, of_mode) in [("major", &mut tables.major), ("minor", &mut tables.minor)] {
        table(to, format_args!("chords.{name}.often"), &mut of_mode.often);
        table(to, format_args!("chords.{name}.first"), &mut of_mode.first);
        table(to, format_args!("chords.{name}.last"), &mut of_mode.last);
        for (kind, roots) in TRIADS.iter().zip(&mut of_mode.degrees) {
            for (i, x) in roots.as_flattened_mut().iter_mut().enumerate() {
                let (root, degree) = (i / 12, i % 12);
                to(
                    format_args!("chords.{name}.degrees.{kind}.{root}.{degree}"),
                    x,
                );
            }
        }
    }
    to(format_args!("key.minor"), &mut tables.key.minor);
    table(to, format_args!("key.sounds"), &mut tables.key.sounds);
    table(to, format_args!("key.last"), &mut tables.key.last);
    to(format_args!("by_ear"), &mut tables.by_ear);
}

/// The tables fitted to `songs`, rounded to hundredths.
pub fn fit(songs: &[&Song], prior: &Prior) -> Tables {
    let mut tables = empty();
    let counts = |song: &&Song| song.is_fitted() && prior.weight(song) > 0.0;
    let fitted = songs.iter().copied().filter(counts);
    let songs = &fitted.collect::<Vec<&Song>>()[..];
    let held = numbers(&mut tables)
        .into_iter()
        .map(|(name, _)| match name.split('.').next() {
            Some("notes") => prior.notes,
            Some("steps") => prior.steps,
            _ => prior.chords,
        });
    let held: Vec<f64> = held.collect();
    let fitted = lowest(vec![0.0; held.len()], |x| {
        let mut tables = empty();
        set(&mut tables, x);
        let parts = all(songs, |song| (loss(&tables, song), prior.weight(song)));
        let mut value = 0.0;
        let mut slope = vec![0.0; x.len()];
        for ((part, mut of_part), weight) in parts {
            value += weight * part;
            let mut slopes = slope.iter_mut();
            each(&mut of_part, |_, part| {
                if let Some(slope) = slopes.next() {
                    *slope += weight * *part;
                }
            });
        }
        for ((slope, x), held) in slope.iter_mut().zip(x).zip(&held) {
            value += held * x * x / 2.0;
            *slope += held * x;
        }
        (value, slope)
    });
    set(&mut tables, &fitted);
    round(&mut tables);
    tables.by_ear = fit_by_ear(songs, &tables, prior);
    tables.key = fit_key(songs, prior);
    round(&mut tables);
    tables
}

fn set(tables: &mut Tables, x: &[f64]) {
    for ((_, number), x) in numbers(tables).into_iter().zip(x) {
        *number = *x;
    }
}

fn round(tables: &mut Tables) {
    for (_, number) in numbers(tables) {
        // Adding 0 makes -0 of it 0.
        *number = (*number * 100.0).round() / 100.0 + 0.0;
    }
}

/// How unlikely the chords of `song` are in its key by `tables`, in natural
/// logarithms, and by how much more with each number.
fn loss(tables: &Tables, song: &Song) -> (f64, Tables) {
    let mut slope = empty();
    if song.places.is_empty() {
        return (0.0, slope);
    }
    let lattice = Lattice::new(tables, song);
    let free = lattice.sum(None, 1.0, &mut slope);
    let written = lattice.sum(Some(&song.chords), -1.0, &mut slope);
    (free - written, slope)
}

struct Lattice<'a> {
    song: &'a Song,
    /// Each chord's semitones above the tonic, and its kind.
    chords: Vec<(usize, usize)>,
    fits: Vec<Vec<f64>>,
    scale: f64,
    steps: [Vec<f64>; 2],
    rest: f64,
}

/// The pitch class of a note above the root of a chord.
fn above(class: usize, tonic: u8, root: usize) -> usize {
    (class + 24 - usize::from(tonic) - root) % 12
}

/// The notes near the end and the start of a place, with their tables.
fn near<'a>(place: &Place, tables: &'a Tables) -> [(Option<u8>, &'a ByKind); 3] {
    [
        (place.last, &tables.last),
        (place.before, &tables.before),
        (place.after, &tables.after),
    ]
}

impl Lattice<'_> {
    fn new<'a>(tables: &Tables, song: &'a Song) -> Lattice<'a> {
        let all = (0..12).flat_map(|root| (0..3).map(move |kind| (root, kind)));
        let chords: Vec<(usize, usize)> = all.filter(|&(root, kind)| is_used(root, kind)).collect();
        let mode = if song.is_minor() {
            &tables.minor
        } else {
            &tables.major
        };
        let ends = song.places.len() - 1;
        let mut scale = 0.0;
        let fits = song.places.iter().enumerate().map(|(at, place)| {
            let fit = |&(root, kind): &(usize, usize)| {
                let above = |class| above(class, song.key.tonic, root);
                let mut fit = mode.often[kind][root];
                for (class, share) in place.sounds.iter().enumerate() {
                    let degree = (class + 12 - usize::from(song.key.tonic)) % 12;
                    let of_degree = mode.degrees[kind][root][degree];
                    fit += share * (tables.sounds[kind][above(class)] + of_degree);
                }
                for (note, table) in near(place, tables) {
                    fit += note.map_or(0.0, |class| table[kind][above(usize::from(class))]);
                }
                if at == 0 {
                    fit += mode.first[kind][root];
                }
                if at == ends {
                    fit += mode.last[kind][root];
                }
                fit
            };
            let fits: Vec<f64> = chords.iter().map(fit).collect();
            let best = fits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            scale += best;
            fits.into_iter().map(|fit| (fit - best).exp()).collect()
        });
        let fits = fits.collect();
        let steps = [0, 1].map(|half: usize| {
            let from = |&(root, kind): &(usize, usize)| {
                let table = &tables.steps[half][kind];
                let step =
                    move |&(to, other): &(usize, usize)| table[other][(to + 12 - root) % 12].exp();
                chords.iter().map(step)
            };
            chords.iter().flat_map(from).collect()
        });
        Lattice {
            song,
            chords,
            fits,
            scale,
            steps,
            rest: tables.rest.exp(),
        }
    }

    fn step(&self, at: usize, from: usize, to: usize) -> f64 {
        let place = &self.song.places[at];
        let step = self.steps[usize::from(!place.opens_bar)][from * self.chords.len() + to];
        if from == to && place.is_rest() {
            step * self.rest
        } else {
            step
        }
    }

    /// The logarithm of the sum over all chains, or those with the chords
    /// `written`; adds to `slope` how often each number counts in them, times
    /// `sign`.
    fn sum(
        &self,
        written: Option<&[Option<(usize, usize)>]>,
        sign: f64,
        slope: &mut Tables,
    ) -> f64 {
        let count = self.chords.len();
        let is_open = |at: usize, chord: usize| {
            let written = written.and_then(|written| written[at]);
            let written = written.filter(|chord| self.chords.contains(chord));
            written.is_none_or(|written| written == self.chords[chord])
        };
        let fit = |at: usize, to: usize| {
            if is_open(at, to) {
                self.fits[at][to]
            } else {
                0.0
            }
        };
        let mut total = self.scale;
        let mut scales = Vec::new();
        let mut before: Vec<Vec<f64>> = Vec::new();
        for at in 0..self.fits.len() {
            let mut row: Vec<f64> = match before.last() {
                None => (0..count).map(|to| fit(at, to)).collect(),
                Some(last) => {
                    let reach = |to| {
                        (0..count)
                            .map(|from| last[from] * self.step(at, from, to))
                            .sum::<f64>()
                    };
                    (0..count)
                        .map(|to| {
                            if is_open(at, to) {
                                fit(at, to) * reach(to)
                            } else {
                                0.0
                            }
                        })
                        .collect()
                }
            };
            let sum: f64 = row.iter().sum();
            row.iter_mut().for_each(|x| *x /= sum);
            total += sum.ln();
            scales.push(sum);
            before.push(row);
        }
        let mut after = vec![1.0; count];
        for at in (0..self.fits.len()).rev() {
            for (chord, after) in after.iter().enumerate() {
                self.count(at, chord, sign * before[at][chord] * after, slope);
            }
            if at == 0 {
                break;
            }
            let place = &self.song.places[at];
            let on: Vec<f64> = (0..count)
                .map(|to| fit(at, to) * after[to] / scales[at])
                .collect();
            let steps = &mut slope.steps[usize::from(!place.opens_bar)];
            for (from, after) in after.iter_mut().enumerate() {
                let (root, kind) = self.chords[from];
                *after = 0.0;
                for (to, &(other_root, other)) in self.chords.iter().enumerate() {
                    let share = self.step(at, from, to) * on[to];
                    *after += share;
                    let share = sign * share * before[at - 1][from];
                    steps[kind][other][(other_root + 12 - root) % 12] += share;
                    if from == to && place.is_rest() {
                        slope.rest += share;
                    }
                }
            }
        }
        total
    }

    fn count(&self, at: usize, chord: usize, share: f64, slope: &mut Tables) {
        let (root, kind) = self.chords[chord];
        let place = &self.song.places[at];
        let above = |class| above(class, self.song.key.tonic, root);
        for (class, sounds) in place.sounds.iter().enumerate() {
            slope.sounds[kind][above(class)] += share * sounds;
        }
        for (note, table) in [
            (place.last, &mut slope.last),
            (place.before, &mut slope.before),
            (place.after, &mut slope.after),
        ] {
            if let Some(class) = note {
                table[kind][above(usize::from(class))] += share;
            }
        }
        let mode = if self.song.is_minor() {
            &mut slope.minor
        } else {
            &mut slope.major
        };
        for (class, sounds) in place.sounds.iter().enumerate() {
            let degree = (class + 12 - usize::from(self.song.key.tonic)) % 12;
            mode.degrees[kind][root][degree] += share * sounds;
        }
        mode.often[kind][root] += share;
        if at == 0 {
            mode.first[kind][root] += share;
        }
        if at + 1 == self.fits.len() {
            mode.last[kind][root] += share;
        }
    }
}

/// The weight by ear with which the most chords are those written, where the
/// songs in major and minor are given the weights by ear of their mode.
fn fit_by_ear(songs: &[&Song], tables: &Tables, prior: &Prior) -> f64 {
    let hits = |by_ear: f64| {
        let tables = Tables {
            by_ear,
            ..tables.clone()
        };
        let hits = all(songs, |song| {
            let (choices, chain) = chain_by_ear(&tables, &song.places, song.key);
            let found = chain.likeliest().into_iter().map(|i| choices[i]);
            let found = found.map(|c| (usize::from((c.root + 12 - song.key.tonic) % 12), c.kind));
            let pairs = found.zip(&song.chords);
            let hits = pairs
                .filter(|(found, written)| Some(*found) == **written)
                .count();
            prior.weight(song) * hits as f64
        });
        hits.into_iter().sum::<f64>()
    };
    let mut best = (0.0, 0.0);
    for tenths in (0..=300).step_by(5) {
        let by_ear = f64::from(tenths) / 10.0;
        let hits = hits(by_ear);
        if hits > best.0 {
            best = (hits, by_ear);
        }
    }
    best.1
}

/// What a share counts in the fit, so that its numbers and those of the last note
/// are held near 0 alike.
const SHARE: f64 = 10.0;

fn fit_key(songs: &[&Song], prior: &Prior) -> OfKey {
    let sung: Vec<&&Song> = songs
        .iter()
        .filter(|song| Sung::of(&song.places).is_some())
        .collect();
    let keys = || {
        (0..24_u8).map(|key| Key::new(key % 12, [Mode::Major, Mode::Minor][usize::from(key / 12)]))
    };
    // For each song and each key, the places of the numbers that count and by
    // how much: minor, 24 for the notes and 24 for the last one.
    let counts = all(&sung, |song| {
        let of_song = Sung::of(&song.places);
        let of_key = |key: Key| {
            let mode = usize::from(key.mode == Mode::Minor);
            let at = |class: usize| mode * 12 + (class + 12 - usize::from(key.tonic)) % 12;
            let mut counts = vec![(0, mode as f64)];
            if let Some(sung) = &of_song {
                let shares = sung.shares.iter().enumerate();
                counts.extend(shares.map(|(class, share)| (1 + at(class), share * SHARE)));
                counts.push((25 + at(usize::from(sung.last)), 1.0));
            }
            counts
        };
        let right = keys().position(|key| key == song.key);
        let weight = prior.weight(song);
        (right, keys().map(of_key).collect::<Vec<_>>(), weight)
    });
    let prior = prior.key;
    let fitted = lowest(vec![0.0; 49], |x| {
        let mut value = 0.0;
        let mut slope = vec![0.0; x.len()];
        for (right, keys, weight) in &counts {
            let score = |counts: &Vec<(usize, f64)>| counts.iter().map(|&(i, n)| x[i] * n).sum();
            let scores: Vec<f64> = keys.iter().map(score).collect();
            let best = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let sum: f64 = scores.iter().map(|s| (s - best).exp()).sum();
            for (key, (counts, score)) in keys.iter().zip(&scores).enumerate() {
                let is_right = Some(key) == *right;
                if is_right {
                    value += weight * (best + sum.ln() - score);
                }
                let share = (score - best).exp() / sum - f64::from(u8::from(is_right));
                for &(i, n) in counts {
                    slope[i] += weight * share * n;
                }
            }
        }
        for (slope, x) in slope.iter_mut().zip(x) {
            value += prior * x * x / 2.0;
            *slope += prior * x;
        }
        (value, slope)
    });
    let row = |from: usize, times: f64| std::array::from_fn(|i| fitted[from + i] * times);
    OfKey {
        minor: fitted[0],
        sounds: [row(1, SHARE), row(13, SHARE)],
        last: [row(25, 1.0), row(37, 1.0)],
    }
}

/// The slope at which the fit ends. The priors bend by 0.1 at least, so a number is
/// then about 0.001 from where it settles, whatever the order of the songs.
const LEVEL: f64 = 1e-4;

/// Where `of`, which gives a value and its slope, is lowest, from `x` on (L-BFGS).
fn lowest(mut x: Vec<f64>, of: impl Fn(&[f64]) -> (f64, Vec<f64>)) -> Vec<f64> {
    const KEPT: usize = 12;
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let add = |a: &mut [f64], b: &[f64], times: f64| {
        a.iter_mut().zip(b).for_each(|(a, b)| *a += times * b);
    };
    let (mut value, mut slope) = of(&x);
    let mut kept: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    for _ in 0..5000 {
        let mut way = slope.clone();
        let mut shares = Vec::new();
        for (moved, bent) in kept.iter().rev() {
            let share = dot(moved, &way) / dot(moved, bent);
            add(&mut way, bent, -share);
            shares.push(share);
        }
        let size = match kept.last() {
            Some((moved, bent)) => dot(moved, bent) / dot(bent, bent),
            None => 1.0 / dot(&slope, &slope).sqrt().max(1e-300),
        };
        way.iter_mut().for_each(|x| *x *= size);
        for ((moved, bent), share) in kept.iter().zip(shares.iter().rev()) {
            let back = dot(bent, &way) / dot(moved, bent);
            add(&mut way, moved, share - back);
        }
        let falls = dot(&slope, &way);
        let mut far = 1.0;
        let (next, next_value, next_slope) = loop {
            let mut next = x.clone();
            add(&mut next, &way, -far);
            let (value_there, slope_there) = of(&next);
            if value_there <= value - 1e-4 * far * falls || far < 1e-9 {
                break (next, value_there, slope_there);
            }
            far /= 2.0;
        };
        if next_value >= value {
            break;
        }
        let mut moved = next.clone();
        add(&mut moved, &x, -1.0);
        let mut bent = next_slope.clone();
        add(&mut bent, &slope, -1.0);
        if dot(&moved, &bent) > 1e-12 {
            kept.push((moved, bent));
            if kept.len() > KEPT {
                kept.remove(0);
            }
        }
        (x, value, slope) = (next, next_value, next_slope);
        if slope.iter().all(|slope| slope.abs() < LEVEL) {
            break;
        }
    }
    x
}
