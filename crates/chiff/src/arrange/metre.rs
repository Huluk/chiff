//! Bars as a score writes them, in ticks, and how strong each place in one is.

use std::f64::consts::LN_2;

use crate::arrange::tune::{Metre, Tune};

impl Metre {
    /// Ticks of a bar; none where they are not whole.
    fn bar(self, quarter: i64) -> Option<i64> {
        let (beats, unit) = (i64::from(self.beats), i64::from(self.unit));
        let whole = 4 * quarter;
        (beats > 0 && unit > 0 && whole % unit == 0).then(|| beats * (whole / unit))
    }
}

impl Tune {
    /// Its bars with a bar line at `downbeat`.
    pub(crate) fn grid(&self, downbeat: i64) -> Grid {
        Grid::new(
            self.quarter,
            self.metre,
            downbeat,
            &self.metre_changes,
            &self.caesuras,
        )
    }
}

/// The share of a stronger place a note held across it keeps.
const SYNCOPATION: f64 = 0.8;

/// The bars of a tune. Its caesuras are left out of them: a time in bars is a
/// tick without the caesuras before it. One at a bar line belongs to the bar
/// it ends.
pub(crate) struct Grid {
    sections: Vec<Section>,
    caesuras: Caesuras,
}

impl Grid {
    /// The first bar line at `downbeat`; from the tick of each of `changes`, in
    /// order, in its metre. `metre` counts as 4/4, a change as none, where a
    /// bar of it is not in whole ticks.
    pub(crate) fn new(
        quarter: i64,
        metre: Metre,
        downbeat: i64,
        changes: &[(i64, Metre)],
        caesuras: &[(i64, i64)],
    ) -> Grid {
        let caesuras = Caesuras::new(caesuras);
        let (metre, bar) = match metre.bar(quarter) {
            Some(bar) => (metre, bar),
            None => (Metre::default(), 4 * quarter),
        };
        let origin = caesuras.in_bars(downbeat);
        let mut sections = vec![Section::new(metre, bar, quarter, None, origin)];
        for &(tick, metre) in changes {
            let Some(bar) = metre.bar(quarter) else {
                continue;
            };
            let from = caesuras.in_bars(tick);
            let before = &sections[sections.len() - 1];
            // Bars as long go on, others start anew.
            let origin = if bar == before.bar() {
                before.origin
            } else {
                from
            };
            sections.push(Section::new(metre, bar, quarter, Some(from), origin));
        }
        Grid { sections, caesuras }
    }

    fn section(&self, at: i64) -> &Section {
        let later = self.sections.iter().rev();
        later
            .into_iter()
            .find(|s| s.from.is_none_or(|from| at >= from))
            .unwrap_or(&self.sections[0])
    }

    /// The time in bars that holds `tick`: within a caesura the moment before.
    fn held(&self, tick: i64) -> i64 {
        let at = self.caesuras.in_bars(tick);
        let within = self.caesuras.tick(at) > tick;
        if within { at - 1 } else { at }
    }

    /// Ticks of a beat of the first metre.
    pub(crate) fn beat(&self) -> i64 {
        self.sections[0].beat()
    }

    /// Ticks of a full bar of the first metre.
    pub(crate) fn bar(&self) -> i64 {
        self.sections[0].bar()
    }

    /// Whether a bar line is at `tick`, no caesura between them.
    pub(crate) fn is_bar_line(&self, tick: i64) -> bool {
        let at = self.caesuras.in_bars(tick);
        self.caesuras.tick(at) == tick && self.section(at).place(at) == 0
    }

    /// The metre at `tick`.
    pub(crate) fn metre_at(&self, tick: i64) -> Metre {
        self.section(self.held(tick)).metre
    }

    /// Whether the beats at `tick` are in threes, as in 6/8 and 9/8.
    pub(crate) fn is_compound(&self, tick: i64) -> bool {
        self.section(self.held(tick)).compound
    }

    /// The first bar line at `tick` or after it.
    pub(crate) fn bar_line_from(&self, tick: i64) -> i64 {
        match self.bars(tick, tick + 1).first() {
            Some(&(start, end)) if start < tick => end,
            _ => tick,
        }
    }

    /// When a sound from `tick` to `end` stops: before a caesura.
    pub(crate) fn sounds_until(&self, tick: i64, end: i64) -> i64 {
        let mut starts = self.caesuras.0.iter().map(|c| c.0);
        starts
            .find(|&start| start > tick)
            .map_or(end, |start| start.min(end))
    }

    pub(crate) fn beat_at(&self, tick: i64) -> i64 {
        self.section(self.held(tick)).beat()
    }

    /// Ticks of a full bar of the metre at `tick`.
    pub(crate) fn bar_at(&self, tick: i64) -> i64 {
        self.section(self.held(tick)).bar()
    }

    /// Whether the bar at `tick` has two halves of whole beats, each of a dotted
    /// quarter note or more, as in 4/4, 2/2 and 6/8.
    pub(crate) fn is_halved(&self, tick: i64, quarter: i64) -> bool {
        let section = self.section(self.held(tick));
        let bar = section.bar();
        bar % 2 == 0 && bar / 2 % section.beat() == 0 && bar >= 3 * quarter
    }

    fn next_bar_line(&self, at: i64) -> i64 {
        let section = self.section(at);
        let next = at - section.place(at) + section.bar();
        let new = self.sections.iter().filter(|s| s.from == Some(s.origin));
        let cut = new.map(|s| s.origin).find(|&from| from > at);
        cut.map_or(next, |from| next.min(from))
    }

    /// The bars that hold a tick from `from` up to `to`: where each starts and
    /// ends.
    pub(crate) fn bars(&self, from: i64, to: i64) -> Vec<(i64, i64)> {
        let mut bars = Vec::new();
        let held = self.held(from);
        let mut line = held - self.section(held).place(held);
        loop {
            let start = self.caesuras.tick(line);
            if start >= to {
                return bars;
            }
            line = self.next_bar_line(line);
            bars.push((start, self.caesuras.tick(line)));
        }
    }

    /// The tick `by` ticks in bars after `tick`.
    pub(crate) fn moved(&self, tick: i64, by: i64) -> i64 {
        self.caesuras.tick(self.caesuras.in_bars(tick) + by)
    }

    /// Ticks in bars from `from` to `to`.
    pub(crate) fn between(&self, from: i64, to: i64) -> i64 {
        self.caesuras.in_bars(to) - self.caesuras.in_bars(from)
    }

    /// How strong `tick` is: 1 on the first beat, 0.5 between bar and beat, 0.3
    /// on a beat, 0.15 on its first parts, 0.08 on finer ones.
    pub(crate) fn weight(&self, tick: i64) -> f64 {
        self.weight_in_bars(self.caesuras.in_bars(tick))
    }

    fn weight_in_bars(&self, at: i64) -> f64 {
        let section = self.section(at);
        match section.level(at) {
            0 => 1.0,
            level if level < section.beat => 0.5,
            level if level == section.beat => 0.3,
            level if level == section.beat + 1 => 0.15,
            _ => 0.08,
        }
    }

    /// The weight of a note of `length` from `start`: that of its start, or
    /// nearly that of the strongest place it is held across.
    pub(crate) fn weight_of_note(&self, start: i64, length: i64) -> f64 {
        let from = self.caesuras.in_bars(start);
        let to = self.caesuras.in_bars(start + length);
        let weight = self.weight_in_bars(from);
        let held = self.strongest_within(from, to);
        held.map_or(weight, |at| {
            weight.max(SYNCOPATION * self.weight_in_bars(at))
        })
    }

    fn strongest_within(&self, from: i64, to: i64) -> Option<i64> {
        let section = self.section(from);
        let bar_line = self.next_bar_line(from);
        let place = from - section.origin;
        let finer = section.sizes[1..]
            .iter()
            .map(|size| (place.div_euclid(*size) + 1) * size + section.origin);
        std::iter::once(bar_line).chain(finer).find(|&at| at < to)
    }
}

/// How long a note of `length` ticks counts, in a unit of `of` ticks: 1 for one
/// unit, 2 for three.
pub(crate) fn lasting(length: i64, of: i64) -> f64 {
    (1.0 + length as f64 / of as f64).ln() / LN_2
}

/// The bars of one metre.
struct Section {
    metre: Metre,
    /// The time in bars it holds from; none for the first.
    from: Option<i64>,
    /// A bar line.
    origin: i64,
    /// Ticks of the bar and of its ever finer parts, down to a sixteenth.
    sizes: Vec<i64>,
    /// Which of the sizes is a beat.
    beat: usize,
    compound: bool,
}

impl Section {
    fn new(metre: Metre, bar: i64, quarter: i64, from: Option<i64>, origin: i64) -> Section {
        let beats = i64::from(metre.beats);
        let compound = beats > 3 && beats % 3 == 0;
        let mut sizes = vec![bar];
        let mut divide = |by: i64| {
            let last = sizes[sizes.len() - 1];
            if last % by == 0 {
                sizes.push(last / by);
            }
            sizes.len() - 1
        };
        let beat = match if compound { beats / 3 } else { beats } {
            1 => 0,
            4 => {
                divide(2);
                divide(2)
            }
            beats => divide(beats),
        };
        if compound {
            divide(3);
        }
        while sizes[sizes.len() - 1] % (quarter / 2) == 0 {
            sizes.push(sizes[sizes.len() - 1] / 2);
        }
        Section {
            metre,
            from,
            origin,
            sizes,
            beat,
            compound,
        }
    }

    fn bar(&self) -> i64 {
        self.sizes[0]
    }

    fn beat(&self) -> i64 {
        self.sizes[self.beat]
    }

    /// Ticks since the bar line.
    fn place(&self, at: i64) -> i64 {
        (at - self.origin).rem_euclid(self.bar())
    }

    /// The index of the largest of the sizes `at` is a multiple of; triplets
    /// count as halves of a beat.
    fn level(&self, at: i64) -> usize {
        let place = self.place(at);
        let finest = self.sizes.len() - 1;
        if let Some(level) = self.sizes.iter().position(|size| place % size == 0) {
            return level;
        }
        let beat = self.beat();
        if !self.compound && beat % 3 == 0 && place % (beat / 3) == 0 {
            return finest.min(self.beat + 1);
        }
        finest
    }
}

/// Silences outside the bars: where each starts and how long it is, in ticks.
struct Caesuras(Vec<(i64, i64)>);

impl Caesuras {
    /// Those of `all` after tick 0, without any that starts within another.
    fn new(all: &[(i64, i64)]) -> Caesuras {
        let mut sorted: Vec<_> = all.iter().filter(|c| c.0 > 0 && c.1 > 0).collect();
        sorted.sort_by_key(|c| c.0);
        let mut kept: Vec<(i64, i64)> = Vec::new();
        for &c in sorted {
            if kept.last().is_none_or(|last| c.0 >= last.0 + last.1) {
                kept.push(c);
            }
        }
        Caesuras(kept)
    }

    /// The time in bars at `tick`, within a caesura as at its start.
    fn in_bars(&self, tick: i64) -> i64 {
        let before = self.0.iter().take_while(|c| c.0 < tick);
        tick - before.map(|c| c.1.min(tick - c.0)).sum::<i64>()
    }

    /// The tick at a time in bars, after a caesura there.
    fn tick(&self, at: i64) -> i64 {
        let mut tick = at;
        for &(start, length) in &self.0 {
            if start > tick {
                break;
            }
            tick += length;
        }
        tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: i64 = 480;

    fn weights(metre: Metre, step: i64) -> Vec<f64> {
        let grid = Grid::new(Q, metre, 0, &[], &[]);
        let bar = grid.bar_at(0);
        (0..bar / step).map(|i| grid.weight(i * step)).collect()
    }

    #[test]
    fn weighs_the_places_of_a_bar() {
        assert_eq!(weights(Metre::default(), Q), [1.0, 0.3, 0.5, 0.3]);
        assert_eq!(
            weights(Metre::new(3, 4), Q / 2),
            [1.0, 0.15, 0.3, 0.15, 0.3, 0.15]
        );
        assert_eq!(
            weights(Metre::new(6, 8), Q / 2),
            [1.0, 0.15, 0.15, 0.3, 0.15, 0.15]
        );
        assert_eq!(weights(Metre::new(1, 4), Q / 3), [1.0, 0.15, 0.15]);
        assert_eq!(weights(Metre::new(1, 4), Q / 4), [1.0, 0.08, 0.15, 0.08]);
        assert_eq!(weights(Metre::new(3, 7), Q), weights(Metre::default(), Q));
    }

    #[test]
    fn starts_bars_anew_where_their_length_changes() {
        let three = Metre::new(3, 4);
        let grid = Grid::new(Q, Metre::default(), Q, &[(6 * Q, three)], &[]);
        assert_eq!(
            grid.bars(Q, 12 * Q),
            [(Q, 5 * Q), (5 * Q, 6 * Q), (6 * Q, 9 * Q), (9 * Q, 12 * Q)]
        );
        let two = Metre::new(2, 2);
        let grid = Grid::new(Q, Metre::default(), 0, &[(6 * Q, two)], &[]);
        assert_eq!(grid.bars(0, 8 * Q), [(0, 4 * Q), (4 * Q, 8 * Q)]);
    }

    #[test]
    fn leaves_caesuras_out_of_the_bars() {
        let grid = Grid::new(Q, Metre::default(), 0, &[], &[(2 * Q, Q), (5 * Q, Q)]);
        assert_eq!(grid.bars(0, 10 * Q), [(0, 6 * Q), (6 * Q, 10 * Q)]);
        assert_eq!(grid.moved(0, 2 * Q), 3 * Q);
        assert_eq!(grid.between(0, 6 * Q), 4 * Q);
        assert_eq!(grid.weight(3 * Q), 0.5);
    }

    #[test]
    fn weighs_a_note_held_across_a_bar_line_by_it() {
        let grid = Grid::new(Q, Metre::default(), 0, &[], &[]);
        assert_eq!(grid.weight_of_note(3 * Q, Q), 0.3);
        assert_eq!(grid.weight_of_note(3 * Q, 2 * Q), SYNCOPATION);
        assert_eq!((lasting(Q, Q), lasting(3 * Q, Q)), (1.0, 2.0));
    }
}
