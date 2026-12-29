//! How loud a timeline is.

use crate::plan::Estimate;
use crate::signal::peak_of;
use crate::synth::loudness::Meter;
use crate::timeline::progress::readable;
use crate::timeline::source::Source;
use crate::timeline::{Loudness, Timeline};

/// Samples [`Timeline::peak`] mixes at once.
pub(super) const PEAK_BLOCK: usize = 4096;

impl Timeline {
    /// [`Timeline::estimate`].
    pub(super) fn estimated(&self) -> f64 {
        let mut estimate = Estimate::new(self.sample_rate, self.samples());
        for part in &self.parts {
            match &part.source {
                Source::Plan(planned) => estimate.add(&planned.plan, part.at, part.gain),
                Source::Audio { samples, .. } => estimate.add_audio(samples, part.at, part.gain),
            }
        }
        estimate.read()
    }

    /// [`Timeline::measure`].
    pub(super) fn measured(&self) -> Option<Loudness> {
        if readable(&self.parts, &self.depth(), 0) < self.samples() {
            return None;
        }
        let mut meter = Meter::new(self.sample_rate, self.channels());
        let mut mixer = self.mixer();
        let mut block = vec![0.0; self.sample_rate as usize * self.channels()];
        loop {
            let count = mixer.fill(&mut block);
            if count == 0 {
                break;
            }
            meter.add(&block[..count]);
        }
        let (loudest, peak) = meter.read();
        Some(Loudness { loudest, peak })
    }

    /// [`Timeline::peak`].
    pub(super) fn highest(&self) -> f32 {
        let mut mixer = self.mixer();
        let mut block = [0.0f32; PEAK_BLOCK];
        let mut peak = 0f64;
        loop {
            let count = mixer.fill(&mut block);
            if count == 0 {
                return peak as f32;
            }
            peak = peak.max(peak_of(&block[..count]));
        }
    }
}
