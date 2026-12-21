//! Level 2: parts planned into the level-1 sounds they need (layers)
//! and where each sounds (placements), mixed by the caller.

mod layer;
mod line;
#[cfg(test)]
pub(crate) mod mix;
#[cfg(test)]
mod parity;
mod part;
mod placement;
mod rules;
mod session;
#[cfg(test)]
mod tests;
mod tuning;

use core::ops::Range;

pub use layer::{Layer, LayerId};
pub use part::{Event, Lead, Part, PartChord, PartNote, Pitch, Texture, Variation};
pub use placement::{Glide, PartFade, Placement, Skip};
pub use session::Session;
pub use tuning::{Tuning, TuningTable};

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Session>();
    send_sync::<Part>();
    send_sync::<Plan>();
    send_sync::<Layer>();
    send_sync::<LayerId>();
    send_sync::<Placement>();
    send_sync::<Tuning>();
};

/// A part checked and planned: its distinct layers and where each sounds.
/// Immutable, `Send + Sync`.
///
/// # The mix
///
/// The contract every caller's mixer keeps. `out` is the part's own buffer
/// of f32, zero at first; arithmetic in f64; `rise(x) = 0.5 − 0.5 cos(π x)`:
///
/// ```text
/// for p in placements, in order:
///     s = p.skip.resolve(layer)
///     n = min(p.count, len(layer) − s)
///     for j in 0..n:
///         left   = n − 1 − j
///         fading = left < p.fade_out ? rise(left / p.fade_out) : 1
///         level  = p.level
///         for g in p.glides, in order:
///             if j < g.at: break
///             level = j >= g.at + g.over ? g.to
///                   : level + (g.to − level) × rise((j − g.at) / g.over)
///         out[p.at + j] = f32(out[p.at + j] + layer[s + j] × p.gain × level × fading)
/// if fade = the part's fade:
///     for i from fade.from on:
///         left = fade.from + fade.over − i
///         out[i] = f32(out[i] × (left ≤ 0 ? 0 : left / fade.over))
/// ```
///
/// The product is taken left to right; each sum is rounded to f32 into
/// `out`. A glide starts from the level the glides before it give at the
/// same sample. The part's fade multiplies the part's own sum: mix each
/// part apart, then add them. Any stretch is mixed from the placements
/// that sound in it ([`Plan::placements_in`]), the same as in the whole.
/// `fixtures/mix.txt` in the crate holds placements, layers and the samples
/// this formula gives (`doc/planner.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    sample_rate: u32,
    layers: Vec<Layer>,
    placements: Vec<Placement>,
    /// The latest end of the placements up to each.
    ends: Vec<u64>,
    fade_out: Option<PartFade>,
}

impl Plan {
    pub(crate) fn new(
        sample_rate: u32,
        layers: Vec<Layer>,
        placements: Vec<Placement>,
        fade_out: Option<PartFade>,
    ) -> Plan {
        let ends = placements
            .iter()
            .scan(0, |end: &mut u64, p| {
                *end = (*end).max(p.at + p.count as u64);
                Some(*end)
            })
            .collect();
        Plan {
            sample_rate,
            layers,
            placements,
            ends,
            fade_out,
        }
    }

    /// The distinct layers, in the order of their first use.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// The session's rate, the layers' and the placements'.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Samples from 0 to the end of the last sound at most: a resolved
    /// [`Skip`] may end a placement earlier.
    pub fn samples(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    /// Where the layers sound, in the order they are added: by `at`.
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// The placements that may sound in `range` (plan samples), in the
    /// order they are added: from the first that ends after its start to
    /// the last that starts before its end, so some of them may end
    /// before it; what a caller mixing a stretch needs.
    pub fn placements_in(&self, range: Range<u64>) -> &[Placement] {
        if range.is_empty() {
            return &[];
        }
        let first = self.ends.partition_point(|&end| end <= range.start);
        let last = self.placements.partition_point(|p| p.at < range.end);
        self.placements.get(first..last).unwrap_or(&[])
    }

    /// The part's own fade-out ([`Part::fade_out_at`]), if any.
    pub fn fade_out(&self) -> Option<PartFade> {
        self.fade_out
    }
}
