//! Holding a sum at the peak limit, as Tontreffer's `LevelRule` does.
//!
//! The sum is cut into cells of 1 ms from its first sample on. A cell whose
//! peak is over [`MAX_PEAK`] pulls the gain to `MAX_PEAK` over that peak,
//! flat over that cell and the one before it, falling to it linearly over
//! the [`ATTACK`] cells before these and rising back to 1 linearly over the
//! [`RELEASE`] cells after. Where pulls overlap the deepest wins; elsewhere
//! the gain is exactly 1. It is taken at each cell's start and runs linearly
//! between them.

use crate::synth::loudness::MAX_PEAK;

const ATTACK: usize = 5;
const RELEASE: usize = 200;

/// Cells after a sample's own its gain depends on.
const AHEAD: usize = ATTACK + 2;

/// Cells mixed at once.
pub(super) const BLOCK: usize = 16;

/// Cells before and after a sample's own that are mixed for it.
pub(super) const REACH: (usize, usize) = (RELEASE + 1, AHEAD + BLOCK);

#[derive(Clone)]
pub(super) struct Limiter {
    /// Samples in a cell, of each channel.
    cell: usize,
    /// How many channels lie side by side in the sum; one gain holds all.
    channels: usize,
    /// The next sample given.
    position: u64,
    /// The next cell to mix.
    next: u64,
    /// The cell `held` and `gains` start with.
    base: u64,
    /// The sum from `base` up to `next`.
    held: Vec<f32>,
    /// The gain at the start of each cell from `base` on, by the cells
    /// mixed so far.
    gains: Vec<f64>,
}

impl Limiter {
    pub(super) fn new(cell: usize, channels: usize) -> Limiter {
        Limiter {
            cell,
            channels,
            position: 0,
            next: 0,
            base: 0,
            held: vec![0.0; (AHEAD + BLOCK) * cell * channels],
            gains: vec![1.0; AHEAD + BLOCK + RELEASE + 1],
        }
    }

    pub(super) fn seek(&mut self, sample: u64) {
        self.position = sample;
        self.base = sample / self.cell as u64;
        self.next = self.base.saturating_sub(1 + RELEASE as u64);
        self.gains.fill(1.0);
    }

    /// The next samples of the sum held at the limit, whole ones of all
    /// channels; `sum` gives the sum
    /// from a sample on, at most [`BLOCK`] cells of it, silence past its
    /// end.
    pub(super) fn fill(&mut self, mut out: &mut [f32], mut sum: impl FnMut(u64, &mut [f32])) {
        let (cell, channels) = (self.cell, self.channels);
        while !out.is_empty() {
            let q = self.position / cell as u64;
            while self.next <= q + AHEAD as u64 {
                self.mix(q, &mut sum);
            }
            let i = (q - self.base) as usize;
            let k = (self.position % cell as u64) as usize;
            let count = (cell - k).min(out.len() / channels);
            let (now, rest) = out.split_at_mut(count * channels);
            let held = &self.held[(i * cell + k) * channels..][..count * channels];
            let (a, b) = (self.gains[i], self.gains[i + 1]);
            if a == 1.0 && b == 1.0 {
                now.copy_from_slice(held);
            } else {
                let both = now
                    .chunks_exact_mut(channels)
                    .zip(held.chunks_exact(channels));
                for (k, (now, held)) in (k..).zip(both) {
                    let t = k as f64 / cell as f64;
                    let gain = a + (b - a) * t;
                    for (to, sample) in now.iter_mut().zip(held) {
                        *to = (f64::from(*sample) * gain) as f32;
                    }
                }
            }
            self.position += count as u64;
            out = rest;
        }
    }

    /// Mixes the next cells, up to [`BLOCK`], keeping those from `q` on, the
    /// cell of the next sample given.
    fn mix(&mut self, q: u64, sum: &mut impl FnMut(u64, &mut [f32])) {
        let (cell, wide) = (self.cell, self.cell * self.channels);
        let gone = (q - self.base) as usize;
        if gone > 0 {
            self.held.copy_within(gone * wide.., 0);
            self.gains.copy_within(gone.., 0);
            let kept = self.gains.len() - gone;
            self.gains[kept..].fill(1.0);
            self.base = q;
        }
        // Cells before `base`, mixed after a seek, count by their peaks alone.
        let (at, cells) = match self.base.checked_sub(self.next) {
            Some(before @ 1..) => (0, before.min(BLOCK as u64) as usize),
            _ => ((self.next - self.base) as usize * wide, BLOCK),
        };
        let first = self.next;
        let end = at + cells * wide;
        sum(first * cell as u64, &mut self.held[at..end]);
        for b in 0..cells {
            let mixed = &self.held[at + b * wide..][..wide];
            let peak = mixed.iter().fold(0f32, |peak, s| peak.max(s.abs()));
            self.pull(first + b as u64, f64::from(peak));
        }
        self.next += cells as u64;
    }

    /// Lowers the gains cell `b` reaches where its `peak` is over the limit.
    fn pull(&mut self, b: u64, peak: f64) {
        if peak <= MAX_PEAK {
            return;
        }
        let need = MAX_PEAK / peak;
        let base = self.base as i64;
        let b = b as i64 - base;
        let from = (b - 1 - ATTACK as i64).max(0);
        for q in from..=b + 1 + RELEASE as i64 {
            let gain = if q < b - 1 {
                need + (1.0 - need) * (b - 1 - q) as f64 / ATTACK as f64
            } else if q <= b + 1 {
                need
            } else {
                need + (1.0 - need) * (q - (b + 1)) as f64 / RELEASE as f64
            };
            let held = &mut self.gains[q as usize];
            if gain < *held {
                *held = gain;
            }
        }
    }
}
