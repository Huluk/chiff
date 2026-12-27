//! What the altos of the preludes do, counted.

use std::collections::BTreeMap;

use crate::preludes::{BEAT, Note, Prelude};

/// A sixteenth note, the notes of a run.
const PART: i64 = BEAT / 4;

/// How far a start may lie from its place: some are written a little early or late.
const NEAR: i64 = 2;

/// The fewest times a run comes that is taken.
const FEWEST: u32 = 5;

/// The distances counted, in semitones under the tune.
const APART: std::ops::RangeInclusive<i64> = 2..=12;

/// The logarithm that stands for next to never.
const NEVER: f64 = -3.0;

#[derive(Debug, Default)]
pub struct Counts {
    /// The runs of four notes, in steps of the scale from each to the next, the most
    /// frequent first.
    pub runs: Vec<([i64; 3], u32)>,
    /// The runs in all, those that start with a note tied over, and those that go on
    /// into the next beat by a step.
    pub all: u32,
    pub tied: u32,
    pub by_step: u32,
    pub go_on: u32,
    /// The notes struck on a beat at each distance from the tune.
    pub apart: BTreeMap<i64, u32>,
    /// The notes on a beat and off it: consonant with the tune and the bass, and in all.
    pub consonant: [(u32, u32); 2],
}

/// `semitones` as steps of the scale, a tritone as neither a fourth nor a fifth.
fn steps(semitones: i64) -> Option<i64> {
    let steps = match semitones.abs() {
        0 => 0,
        1 | 2 => 1,
        3 | 4 => 2,
        5 => 3,
        7 => 4,
        8 | 9 => 5,
        10 | 11 => 6,
        12 => 7,
        _ => return None,
    };
    Some(steps * semitones.signum())
}

fn sounding(notes: &[Note], at: i64) -> Option<&Note> {
    notes
        .iter()
        .find(|n| n.start <= at + NEAR && at + NEAR < n.end)
}

pub fn count(preludes: &[Prelude]) -> Counts {
    let mut counts = Counts::default();
    let mut runs: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    for prelude in preludes {
        let beats = prelude.tune.iter().map(|n| n.end).max().unwrap_or(0) / BEAT;
        for beat in 0..beats {
            let at = |part: i64| beat * BEAT + part * PART;
            let notes = [0, 1, 2, 3, 4].map(|part| sounding(&prelude.alto, at(part)));
            let struck =
                |part: usize| notes[part].filter(|n| (n.start - at(part as i64)).abs() <= NEAR);
            let (Some(first), Some(b), Some(c), Some(d)) =
                (notes[0], struck(1), struck(2), struck(3))
            else {
                continue;
            };
            counts.all += 1;
            counts.tied += u32::from(struck(0).is_none());
            if let Some(next) = notes[4] {
                counts.go_on += 1;
                let far = (next.key - d.key).abs();
                counts.by_step += u32::from(matches!(far, 1 | 2));
            }
            let moves = [b.key - first.key, c.key - b.key, d.key - c.key].map(steps);
            if let [Some(x), Some(y), Some(z)] = moves
                && x != 0
                && y != 0
                && z != 0
            {
                *runs.entry([x, y, z]).or_default() += 1;
            }
        }
        for note in &prelude.alto {
            let Some(tune) = sounding(&prelude.tune, note.start) else {
                continue;
            };
            let under = tune.key - note.key;
            let place = (note.start + NEAR).rem_euclid(BEAT);
            let on_beat = place <= 2 * NEAR;
            if on_beat && APART.contains(&under) {
                *counts.apart.entry(under).or_default() += 1;
            }
            if let Some(bass) = sounding(&prelude.bass, note.start) {
                let above = (note.key - bass.key).rem_euclid(12);
                let consonant = matches!(above, 0 | 3 | 4 | 7 | 8 | 9)
                    && matches!(under.rem_euclid(12), 0 | 3 | 4 | 5 | 7 | 8 | 9);
                let (good, all) = &mut counts.consonant[usize::from(!on_beat)];
                *good += u32::from(consonant);
                *all += 1;
            }
        }
    }
    counts.runs = runs.into_iter().filter(|run| run.1 >= FEWEST).collect();
    counts
        .runs
        .sort_by_key(|&(run, often)| (std::cmp::Reverse(often), run));
    counts
}

/// The logarithm of `count` in `of`, to a tenth.
fn likely(count: f64, of: f64) -> f64 {
    let tenths = (10.0 * (count / of).ln().max(NEVER)).round();
    // No -0.0.
    if tenths == 0.0 { 0.0 } else { tenths / 10.0 }
}

impl Counts {
    /// How likely the voice lies at each distance on a beat, against evenly.
    pub fn apart(&self) -> Vec<f64> {
        let all: u32 = self.apart.values().sum();
        let evenly = f64::from(all) / APART.count() as f64;
        let often = |far: i64| f64::from(self.apart.get(&far).copied().unwrap_or(0));
        APART.map(|far| likely(often(far), evenly)).collect()
    }

    /// How likely a note is dissonant, against consonant, on a beat and off it.
    pub fn out(&self) -> [f64; 2] {
        self.consonant
            .map(|(good, all)| likely(f64::from(all - good), f64::from(good)))
    }

    pub fn step(&self) -> f64 {
        likely(self.by_step.into(), self.go_on.into())
    }

    pub fn tied(&self) -> f64 {
        likely(self.tied.into(), self.all.into())
    }
}
