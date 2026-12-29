//! What of a timeline is rendered, and what comes next.

use std::sync::Arc;

use crate::error::Error;
use crate::time::{Micros, samples_for};
use crate::timeline::Timeline;
use crate::timeline::limiter::REACH;
use crate::timeline::placed::Placed;
use crate::timeline::room::Tail;

impl Timeline {
    /// [`Timeline::render_next`].
    pub(super) fn render_soonest(&self, from: u64) -> Result<bool, Error> {
        let from = self.depth().from(from);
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

    /// How far its samples reach into the sum of its parts.
    pub(super) fn depth(&self) -> Depth {
        Depth {
            cell: self.limited.then(|| limiter_cell(self.sample_rate) as u64),
            tail: self.room.as_ref().map(|room| room.tail.clone()),
        }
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

/// How far a sample reaches into the sum of the parts: through a limiter of
/// `cell`s and a room's `tail`, if any.
#[derive(Debug, Clone)]
pub(super) struct Depth {
    cell: Option<u64>,
    tail: Option<Arc<Tail>>,
}

impl Depth {
    /// The first sample mixed to read from `from` on.
    fn from(&self, from: u64) -> u64 {
        let from = self.cell.map_or(from, |cell| {
            (from / cell).saturating_sub(REACH.0 as u64) * cell
        });
        let tail = self.tail.as_ref();
        tail.map_or(from, |tail| tail.reach(from))
    }

    /// The sample that can be read up to where the sum can up to `at`.
    fn to(&self, at: u64) -> u64 {
        let at = self.tail.as_ref().map_or(at, |tail| tail.whole(at));
        self.cell.map_or(at, |cell| {
            (at / cell + 1).saturating_sub(REACH.1 as u64) * cell
        })
    }
}

/// The sample up to which `parts` can be read from `from` on, `depth` deep,
/// before one needs a sound not rendered yet; the highest number where none
/// does.
pub(super) fn readable(parts: &[Placed], depth: &Depth, from: u64) -> u64 {
    let from = depth.from(from);
    let missing = parts
        .iter()
        .filter_map(|part| part.soonest(from, |slot| !slot.is_rendered()))
        .map(|(at, _)| at)
        .min();
    missing.map_or(u64::MAX, |at| depth.to(at))
}
