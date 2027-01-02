//! A melody in passages, for the planner: each a phrase or more, rendered by
//! itself, so that a long melody sounds before all of it is rendered. The bows
//! are led over the whole melody. Added, the passages are the whole rendered at once
//! up to the first of them, and past it but for how far in its swing the string
//! is where one takes over.

use core::fmt::Write;

use super::bow::{Bowed, play, play_together};
use super::phrase::{Led, lead};
use super::together::{Stop, goes_on, strokes};
use super::{RELEASE, bowed, close};
use crate::instrument::Cello;
use crate::plan::legato::{Legato, Step};
use crate::time::{Micros, samples_for};

/// From how long on a passage ends also where the pitch goes on into the next.
const LONG: f64 = 30.0;

/// The part of a melody that a clip plays: its steps hold a note more before and
/// after, where there is one, as the bow comes from there and goes on there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Passage {
    /// Whether the first note of its steps is only what comes before.
    before: bool,
    /// How many notes it plays.
    count: usize,
    /// Whether its first bow goes the way of the melody's first.
    down: bool,
    /// How its bows are led, none in a melody of one bow.
    led: Vec<Led>,
    /// Of a harmony, what its strings do on each note of its steps, which are its
    /// line; of a melody none.
    stops: Vec<Vec<Stop>>,
}

/// A passage of a melody: its first note and how many it plays, the steps from
/// the note before it on, and how many samples after those its sound starts.
pub(crate) struct Played {
    pub(crate) first: usize,
    pub(crate) count: usize,
    pub(crate) passage: Passage,
    /// Of the melody's steps.
    pub(crate) steps: core::ops::Range<usize>,
}

/// The passages of the melody of `steps` on `cello`, drawn from `seed`, at `rate`, phrased by
/// `written`, the Hz of each of its notes, or of the one that it ornaments. Of a
/// harmony the steps are its line, with the `stops` of each note; of a melody none.
pub(crate) fn passages(
    cello: &Cello,
    steps: &[Step],
    stops: &[Vec<Stop>],
    written: &[f64],
    seed: i64,
    rate: u32,
) -> Vec<Played> {
    let (notes, ..) = bowed(cello, steps, seed, rate);
    let led = lead(&notes, written, rate);
    // The step of each note.
    let at: Vec<usize> = (0..steps.len())
        .filter(|&i| matches!(steps[i], Step::Note(_)))
        .collect();
    let mut firsts = Vec::new();
    for (i, note) in notes.iter().enumerate() {
        let Some(&from) = firsts.last() else {
            firsts.push(0);
            continue;
        };
        let opens = led.iter().any(|led| led.opens && led.start == note.start);
        let long = (note.start - notes[from].start) as f64 / f64::from(rate);
        let parts = if stops.is_empty() {
            parts(&notes[i - 1], note)
        } else {
            !notes[i - 1].joined || !goes_on(&stops[i - 1], &stops[i])
        };
        if opens && !note.slurred && (parts || long > LONG) {
            firsts.push(i);
        }
    }
    let ends = firsts.iter().skip(1).copied().chain([notes.len()]);
    firsts
        .iter()
        .zip(ends)
        .map(|(&first, end)| {
            let bows = notes[1..=first].iter().filter(|note| !note.slurred);
            let until = notes.get(end).map_or(usize::MAX, |next| next.start);
            let own = notes[first].start..until;
            Played {
                first,
                count: end - first,
                passage: Passage {
                    before: first > 0,
                    count: end - first,
                    down: bows.count() % 2 == 0,
                    led: led
                        .iter()
                        .filter(|led| own.contains(&led.start))
                        .copied()
                        .collect(),
                    stops: if stops.is_empty() {
                        Vec::new()
                    } else {
                        stops[first.saturating_sub(1)..(end + 1).min(stops.len())].to_vec()
                    },
                },
                steps: at[first.saturating_sub(1)]..at.get(end).map_or(steps.len(), |&at| at + 1),
            }
        })
        .collect()
}

/// Whether the string need not swing on from `last` into `next`: after a rest, on
/// another string or at another pitch.
fn parts(last: &Bowed, next: &Bowed) -> bool {
    !last.joined || last.string != next.string || last.hz != next.hz
}

/// The notes of `melody`, a passage on `cello`, from the first it plays on, at sample 0; how
/// many samples after its steps begin that is, before them where negative, and how many
/// it renders to.
fn notes(cello: &Cello, melody: &Legato, passage: &Passage, rate: u32) -> (Vec<Bowed>, i64, usize) {
    let before = usize::from(passage.before);
    let seed = (melody.seed as i64).wrapping_sub(before as i64);
    let (mut notes, lead_in, _) = bowed(cello, &melody.steps, seed, rate);
    notes.drain(..before);
    let from = notes[0].start;
    for note in &mut notes {
        note.start -= from;
        note.written -= from;
        note.end -= from;
        note.written_end = note.written_end.saturating_sub(from);
    }
    let mut at = Micros(0);
    let mut left = before + passage.count;
    for step in &melody.steps {
        match step {
            Step::Rest(length) => at.0 += length.0,
            Step::Note(_) if left == 0 => break,
            Step::Note(note) => {
                at.0 += note.length.0;
                left -= 1;
            }
        }
        if left == 0 {
            break;
        }
    }
    let from = from as i64 - lead_in as i64;
    let total = samples_for(Micros(at.0 + RELEASE.0), rate) - from;
    (notes, from, total as usize)
}

/// How many samples after the start of the steps of `melody`, `passage` on `cello`,
/// it sounds, before it where negative, and how many it renders to at `rate`.
pub(crate) fn extent(cello: &Cello, melody: &Legato, passage: &Passage, rate: u32) -> (i64, usize) {
    let (_, from, total) = notes(cello, melody, passage, rate);
    (from, total)
}

/// Appends `melody`, `passage` on `cello`, at `rate` to `out`; returns how many
/// samples it appended.
pub(crate) fn render(
    cello: &Cello,
    melody: &Legato,
    passage: &Passage,
    rate: u32,
    out: &mut Vec<f32>,
) -> usize {
    let (notes, _, total) = notes(cello, melody, passage, rate);
    let bows = notes[..passage.count]
        .iter()
        .enumerate()
        .filter(|(i, note)| *i == 0 || !note.slurred);
    let led: Vec<Led> = passage
        .led
        .iter()
        .zip(bows)
        .map(|(led, (_, note))| led.starting(note.start))
        .collect();
    let start = out.len();
    let (count, down) = (passage.count, passage.down);
    if passage.stops.is_empty() {
        play(&notes, count, &led, down, total, cello.vibrato, rate, out);
    } else {
        let stops = &passage.stops[usize::from(passage.before)..];
        let bows = strokes(&notes, stops, rate);
        let of_next = notes[count..].iter().any(|next| !next.slurred);
        let count = bows.len() - usize::from(of_next);
        play_together(&bows, count, &led, down, total, cello.vibrato, rate, out);
    }
    close(rate, &mut out[start..]);
    total
}

impl Passage {
    /// How many strings sound on each of its notes.
    #[cfg(test)]
    pub(crate) fn strings(&self) -> Vec<usize> {
        self.stops.iter().map(Vec::len).collect()
    }

    /// How many dB louder its two strings are than one, on average.
    pub(crate) fn louder(&self) -> f64 {
        let (mut power, mut long) = (0.0, 0.0);
        for stops in &self.stops {
            let length = |stop: &Stop| stop.length.0 as f64;
            long += stops.iter().map(length).fold(0.0, f64::max);
            power += stops
                .iter()
                .map(|stop| stop.share.powi(2) * length(stop))
                .sum::<f64>();
        }
        if power > 0.0 && long > 0.0 {
            10.0 * (power / long).log10()
        } else {
            0.0
        }
    }

    /// Writes to `id` what its samples depend on, its steps aside.
    pub(crate) fn write_id(&self, id: &mut String) {
        let (before, down) = (u8::from(self.before), u8::from(self.down));
        let _ = write!(id, "-p{before}_{}_{down}", self.count);
        for led in &self.led {
            let [level, from, to, fullest] = led.shape().map(f64::to_bits);
            let _ = write!(id, "-w{level:016x}_{from:016x}_{to:016x}_{fullest:016x}");
        }
        for stops in &self.stops {
            id.push_str("-on");
            stops.iter().for_each(|stop| stop.write_id(id));
        }
    }
}
