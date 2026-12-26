//! The chords of a melody as a chain, one for each of its places: how well each
//! chord goes with what is sung there and how well it follows the one before
//! (a conditional random field). Its tables are fitted, see `tuning/chords`.

use crate::arrange::harmony::ChordKind;
use crate::arrange::places::Place;

/// For each kind of triad (major, minor, diminished), by semitones above its
/// root.
pub type ByKind = [[f64; 12]; 3];

pub const KINDS: [ChordKind; 3] = [ChordKind::Major, ChordKind::Minor, ChordKind::Diminished];

/// What the chords are found by, in natural logarithms.
#[derive(Debug, Clone, PartialEq)]
pub struct Tables {
    /// How well a note goes with a chord: one that fills its place, its last, one
    /// just before and one just after it.
    pub sounds: ByKind,
    pub last: ByKind,
    pub before: ByKind,
    pub after: ByKind,
    /// How well a chord follows another at the start of a bar and in its middle:
    /// by the kinds of the first and of the second, then by the semitones up from
    /// root to root.
    pub steps: [[ByKind; 3]; 2],
    /// How much rather a chord goes on where nothing is sung.
    pub rest: f64,
    pub major: OfMode,
    pub minor: OfMode,
    /// What the weights by ear, of Dorian and Mixolydian, count here.
    pub by_ear: f64,
    pub key: OfKey,
}

/// How often each chord of a mode comes, and how much more often first and last,
/// by the kind and the semitones of its root above the tonic.
#[derive(Debug, Clone, PartialEq)]
pub struct OfMode {
    pub often: ByKind,
    pub first: ByKind,
    pub last: ByKind,
    /// How well a note that fills its place goes with each chord besides, by
    /// the note's semitones above the tonic.
    pub degrees: [[[f64; 12]; 12]; 3],
}

/// What the key is guessed by; the rows are major and minor, by semitones above
/// the tonic.
#[derive(Debug, Clone, PartialEq)]
pub struct OfKey {
    /// How much oftener a tune is in minor.
    pub minor: f64,
    /// Each note, times its share of the time sung, and the last one.
    pub sounds: [[f64; 12]; 2],
    pub last: [[f64; 12]; 2],
}

/// A chord to choose: its root's pitch class, which of [`KINDS`] it is, what it
/// counts anywhere, first and last, and what each pitch class adds that fills its
/// place.
#[derive(Debug, Clone, Copy)]
pub struct Choice {
    pub root: u8,
    pub kind: usize,
    pub often: f64,
    pub first: f64,
    pub last: f64,
    pub notes: [f64; 12],
}

/// Whether major and minor use the chord: all major and minor triads, and the
/// diminished ones on the second, the raised fourth and the seventh.
pub fn is_used(above: usize, kind: usize) -> bool {
    kind < 2 || matches!(above, 2 | 6 | 11)
}

impl OfMode {
    pub fn choices(&self, tonic: u8) -> Vec<Choice> {
        let all = (0..12).flat_map(|above| (0..3).map(move |kind| (above, kind)));
        let used = all.filter(|&(above, kind)| is_used(above, kind));
        used.map(|(above, kind)| Choice {
            root: ((usize::from(tonic) + above) % 12) as u8,
            kind,
            often: self.often[kind][above],
            first: self.first[kind][above],
            last: self.last[kind][above],
            notes: std::array::from_fn(|class| {
                self.degrees[kind][above][(class + 12 - usize::from(tonic) % 12) % 12]
            }),
        })
        .collect()
    }
}

fn above(class: u8, root: u8) -> usize {
    usize::from((class % 12 + 12 - root) % 12)
}

impl Tables {
    pub fn step(&self, half: usize, from: &Choice, to: &Choice) -> f64 {
        self.steps[half][from.kind][to.kind][above(to.root, from.root)]
    }

    fn fit(&self, place: &Place, choice: &Choice) -> f64 {
        let Choice { root, kind, .. } = *choice;
        let sounds = (0..12_u8).map(|class| {
            let at = usize::from(class);
            place.sounds[at] * (self.sounds[kind][above(class, root)] + choice.notes[at])
        });
        let near = [
            (place.last, &self.last),
            (place.before, &self.before),
            (place.after, &self.after),
        ];
        let near = near
            .into_iter()
            .filter_map(|(note, table)| Some(table[kind][above(note?, root)]));
        sounds.sum::<f64>() + near.sum::<f64>() + choice.often
    }
}

/// The factors of a chain of `choices` at `places`.
pub struct Chain {
    /// How well each choice fits at each place: a factor, at most 1.
    fits: Vec<Vec<f64>>,
    /// The factors from each choice, in rows, to each, into a bar and its middle.
    steps: [Vec<f64>; 2],
    /// Which of the steps leads to each place, and the factor of staying.
    ways: Vec<(usize, f64)>,
}

impl Chain {
    /// `step` is how well one choice follows another, into a bar (0) or its middle
    /// (1).
    pub fn new(
        tables: &Tables,
        places: &[Place],
        choices: &[Choice],
        step: impl Fn(usize, &Choice, &Choice) -> f64,
    ) -> Chain {
        let ends = places.len().saturating_sub(1);
        let fits = places.iter().enumerate().map(|(i, place)| {
            let fit = |choice: &Choice| {
                let first = if i == 0 { choice.first } else { 0.0 };
                let last = if i == ends { choice.last } else { 0.0 };
                tables.fit(place, choice) + first + last
            };
            let fits: Vec<f64> = choices.iter().map(fit).collect();
            let best = fits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            fits.into_iter().map(|fit| (fit - best).exp()).collect()
        });
        let fits = fits.collect();
        let step = &step;
        let steps = [0, 1].map(|half: usize| {
            let from = |from| choices.iter().map(move |to| step(half, from, to).exp());
            choices.iter().flat_map(from).collect()
        });
        let way = |place: &Place| {
            let stays = if place.is_rest() {
                tables.rest.exp()
            } else {
                1.0
            };
            (usize::from(!place.opens_bar), stays)
        };
        Chain {
            fits,
            steps,
            ways: places.iter().map(way).collect(),
        }
    }

    /// The factor from choice `from` to `to` at place `at`.
    fn step(&self, at: usize, from: usize, to: usize) -> f64 {
        let (steps, stays) = self.ways[at];
        let step = self.steps[steps][from * self.fits[at].len() + to];
        if from == to { step * stays } else { step }
    }

    /// The share of each choice at each place by what came until then.
    fn forward(&self) -> Vec<Vec<f64>> {
        let mut shares: Vec<Vec<f64>> = Vec::with_capacity(self.fits.len());
        for (at, fits) in self.fits.iter().enumerate() {
            let mut row = match shares.last() {
                None => fits.clone(),
                Some(before) => {
                    let reach = |to: usize| {
                        let from = before.iter().enumerate();
                        from.map(|(from, share)| share * self.step(at, from, to))
                            .sum::<f64>()
                    };
                    fits.iter()
                        .enumerate()
                        .map(|(to, fit)| fit * reach(to))
                        .collect()
                }
            };
            level(&mut row);
            shares.push(row);
        }
        shares
    }

    /// The likeliest choice at each place, whatever the others are; the first of
    /// equals.
    pub fn likeliest(&self) -> Vec<usize> {
        let mut shares = self.forward();
        let mut later: Vec<f64> = vec![1.0; self.fits.first().map_or(0, Vec::len)];
        for at in (0..shares.len()).rev() {
            for (share, later) in shares[at].iter_mut().zip(&later) {
                *share *= later;
            }
            if at > 0 {
                let onward = |from: usize| {
                    let to = self.fits[at].iter().zip(&later).enumerate();
                    to.map(|(to, (fit, later))| self.step(at, from, to) * fit * later)
                        .sum()
                };
                later = (0..later.len()).map(onward).collect();
                level(&mut later);
            }
        }
        let best = |row: Vec<f64>| {
            let better = |best: (usize, f64), (i, share): (usize, f64)| {
                if share > best.1 { (i, share) } else { best }
            };
            row.into_iter()
                .enumerate()
                .fold((0, f64::NEG_INFINITY), better)
                .0
        };
        shares.into_iter().map(best).collect()
    }
}

/// Makes the sum of `row` 1.
fn level(row: &mut [f64]) {
    let sum: f64 = row.iter().sum();
    for x in row {
        *x /= sum;
    }
}
