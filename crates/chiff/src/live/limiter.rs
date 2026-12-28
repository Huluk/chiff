//! Holding a live sum at the peak limit with next to no delay.
//!
//! The sum comes in cells of 1 ms. The gain runs linearly over each cell, and
//! at both its ends is at most what the cell's peak needs, so that no sample
//! goes over. That takes knowing one cell ahead: the timeline's limiter looks
//! further, which a key struck now has no time for. The gain rises back over
//! 200 ms, as there.

use crate::synth::loudness::MAX_PEAK;

/// Cells over which the gain rises from 0 to 1.
const RELEASE: f64 = 200.0;

pub(super) struct Limiter {
    /// The cell given next, not yet held.
    cell: Vec<f32>,
    /// What gain it needs.
    needs: f64,
    /// The gain at its start.
    gain: f64,
}

impl Limiter {
    pub(super) fn new(cell: usize) -> Limiter {
        Limiter {
            cell: vec![0.0; cell],
            needs: 1.0,
            gain: 1.0,
        }
    }

    /// Takes the sum's next cell from `cell` and leaves there the one before,
    /// held at the limit.
    pub(super) fn hold(&mut self, cell: &mut [f32]) {
        let peak = cell.iter().fold(0f32, |peak, s| peak.max(s.abs()));
        let needs = (MAX_PEAK / f64::from(peak)).min(1.0);
        let end = needs.min(self.needs).min(self.gain + 1.0 / RELEASE);
        self.cell.swap_with_slice(cell);
        if self.gain != 1.0 || end != 1.0 {
            let step = (end - self.gain) / cell.len() as f64;
            for (i, sample) in cell.iter_mut().enumerate() {
                *sample = (f64::from(*sample) * (self.gain + step * i as f64)) as f32;
            }
        }
        (self.needs, self.gain) = (needs, end);
    }
}
