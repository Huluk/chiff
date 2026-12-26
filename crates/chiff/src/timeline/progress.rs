//! What of a timeline is rendered, and what comes next.

use crate::error::Error;
use crate::time::{Micros, samples_for};
use crate::timeline::Timeline;
use crate::timeline::limiter::REACH;
use crate::timeline::placed::Placed;

impl Timeline {
    /// [`Timeline::render_next`].
    pub(super) fn render_soonest(&self, from: u64) -> Result<bool, Error> {
        let from = needed_from(self.cell(), from);
        loop {
            let next = self
                .parts
                .iter()
                .filter_map(|part| part.soonest(from, |slot| !slot.is_taken()))
                .min_by_key(|(at, _)| *at);
            match next {
                None => return Ok(false),
                Some((_, slot)) if slot.render(&self.levels)? => return Ok(true),
                Some(_) => {}
            }
        }
    }

    /// Samples in a cell of its limiter, none where it has none.
    pub(super) fn cell(&self) -> Option<u64> {
        self.limited.then(|| limiter_cell(self.sample_rate) as u64)
    }

    /// How many samples the latest side of a part is late.
    pub(super) fn delay(&self) -> u64 {
        self.parts.iter().map(Placed::delay).max().unwrap_or(0)
    }
}

/// Samples in a cell of the limiter, 1 ms.
pub(super) fn limiter_cell(sample_rate: u32) -> usize {
    samples_for(Micros(1000), sample_rate) as usize
}

/// The first sample mixed to read from `from` on, through a limiter of
/// `cell`s if any.
pub(super) fn needed_from(cell: Option<u64>, from: u64) -> u64 {
    cell.map_or(from, |cell| {
        (from / cell).saturating_sub(REACH.0 as u64) * cell
    })
}

/// The sample up to which `parts` can be read from `from` on, through a
/// limiter of `cell`s if any, before one needs a sound not rendered yet;
/// the highest number where none does.
pub(super) fn readable(parts: &[Placed], cell: Option<u64>, from: u64) -> u64 {
    let from = needed_from(cell, from);
    let missing = parts
        .iter()
        .filter_map(|part| part.soonest(from, |slot| !slot.is_rendered()))
        .map(|(at, _)| at)
        .min();
    match (missing, cell) {
        (None, _) => u64::MAX,
        (Some(at), None) => at,
        (Some(at), Some(cell)) => (at / cell + 1).saturating_sub(REACH.1 as u64) * cell,
    }
}
