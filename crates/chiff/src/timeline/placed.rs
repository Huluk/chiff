//! A part placed on a timeline.

use crate::timeline::Stereo;
use crate::timeline::sides::Side;
use crate::timeline::slot::Slot;
use crate::timeline::source::Source;

/// A part where it sounds.
#[derive(Debug, Clone)]
pub(super) struct Placed {
    pub(super) source: Source,
    /// The timeline's sample it starts on.
    pub(super) at: u64,
    pub(super) gain: f64,
    pub(super) pan: f64,
    /// The left and the right one, `gain` counted in, in stereo.
    pub(super) sides: Option<[Side; 2]>,
}

impl Placed {
    /// Sets its sides for `stereo`, none for mono.
    pub(super) fn place(&mut self, stereo: Option<Stereo>) {
        self.sides = stereo.map(|stereo| {
            let sides = stereo.sides(self.pan, self.source.sample_rate());
            sides.map(|side| Side {
                gain: side.gain * self.gain,
                ..side
            })
        });
    }

    /// How many samples after `at` its later side starts.
    pub(super) fn delay(&self) -> u64 {
        self.sides
            .map_or(0, |[left, right]| left.delay.max(right.delay))
    }

    /// [`Planned::soonest`], in the timeline's samples.
    pub(super) fn soonest(
        &self,
        from: u64,
        wanted: impl Fn(&Slot) -> bool,
    ) -> Option<(u64, &Slot)> {
        let Source::Plan(planned) = &self.source else {
            return None;
        };
        planned
            .soonest(from.saturating_sub(self.at + self.delay()), wanted)
            .map(|(at, slot)| (self.at + at, slot))
    }

    /// The sample after its last; 0 for one of no samples.
    pub(super) fn end(&self) -> u64 {
        match self.source.samples() {
            0 => 0,
            samples => self.at + samples + self.delay(),
        }
    }

    /// Where its last note is let go; 0 for one of no samples.
    pub(super) fn held(&self) -> u64 {
        match self.source.samples() {
            0 => 0,
            _ => self.at + self.source.held(),
        }
    }
}
