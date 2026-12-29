//! A timeline read block by block.

use std::sync::Arc;

use crate::timeline::limiter::Limiter;
use crate::timeline::placed::Placed;
use crate::timeline::progress::Depth;
use crate::timeline::room::Reverb;

/// A play head on a [`crate::Timeline`], from [`crate::Timeline::mixer`]. It owns what it
/// needs, so it can move to an audio thread, and gives the same samples,
/// bit for bit, in blocks of any size and from any start.
///
/// It never waits for a sound: where one is not rendered yet
/// ([`crate::Timeline::render_next`]) it stops short.
///
/// Neither [`Mixer::fill`] nor [`Mixer::seek`] allocates, locks or fails.
/// Cloning one allocates, and dropping one frees its buffers and perhaps
/// the samples it shares: do both off the audio thread.
#[derive(Clone)]
pub struct Mixer {
    pub(super) sample_rate: u32,
    pub(super) channels: usize,
    pub(super) parts: Arc<[Placed]>,
    pub(super) samples: u64,
    pub(super) position: u64,
    /// The sample up to which it can be read from `position` on, as last
    /// looked up: it may be further by now.
    pub(super) readable: u64,
    pub(super) depth: Depth,
    pub(super) reverb: Option<Reverb>,
    pub(super) limiter: Option<Limiter>,
    /// One plan's own sum, before its sides part.
    pub(super) own: Vec<f32>,
}

impl Mixer {
    /// Goes to `sample` of the timeline. On a limited timeline the next
    /// [`Mixer::fill`] then mixes the 0.2 s before it too, which its gain
    /// depends on, and in a room what that still rings with.
    pub fn seek(&mut self, sample: u64) {
        if sample != self.position {
            self.position = sample;
            self.readable = 0;
            if let Some(limiter) = &mut self.limiter {
                limiter.seek(sample);
            }
        }
    }

    /// The timeline's rate.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// 1, or 2 on a timeline in stereo.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The timeline's length when the mixer was made
    /// ([`crate::Timeline::samples`]).
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// The timeline's sample the next [`Mixer::fill`] starts with.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Fills `out` with the timeline's next samples and goes on after them.
    /// Gives how many there were: past the timeline's end, and from a sound
    /// on that is not rendered yet, `out` is filled with silence, which does
    /// not count; the next call goes on from there. It is at its end where
    /// [`Mixer::position`] is [`Mixer::samples`].
    ///
    /// In stereo a left and a right sample take turns, the left first: `out`
    /// holds two for each step of [`Mixer::position`], and both count. Its
    /// length should be even; the last place of another stays silent.
    pub fn fill(&mut self, out: &mut [f32]) -> usize {
        self.mix(out)
    }
}
