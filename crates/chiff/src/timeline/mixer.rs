//! A timeline read block by block.

use core::fmt;
use std::sync::Arc;

use crate::timeline::limiter::{BLOCK, Limiter};
use crate::timeline::part::Source;
use crate::timeline::{Placed, Timeline, limiter_cell, readable};

/// A play head on a [`Timeline`], from [`Timeline::mixer`]. It owns what it
/// needs, so it can move to an audio thread, and gives the same samples,
/// bit for bit, in blocks of any size and from any start.
///
/// It never waits for a sound: where one is not rendered yet
/// ([`Timeline::render_next`]) it stops short.
///
/// Neither [`Mixer::fill`] nor [`Mixer::seek`] allocates, locks or fails.
/// Cloning one allocates, and dropping one frees its buffers and perhaps
/// the samples it shares: do both off the audio thread.
#[derive(Clone)]
pub struct Mixer {
    sample_rate: u32,
    parts: Arc<[Placed]>,
    samples: u64,
    position: u64,
    /// The sample up to which it can be read from `position` on, as last
    /// looked up: it may be further by now.
    readable: u64,
    cell: Option<u64>,
    limiter: Option<Limiter>,
    /// One plan's own sum.
    own: Vec<f32>,
}

impl Mixer {
    pub(super) fn new(timeline: &Timeline) -> Mixer {
        let cell = limiter_cell(timeline.sample_rate);
        Mixer {
            sample_rate: timeline.sample_rate,
            parts: timeline.parts.as_slice().into(),
            samples: timeline.samples(),
            position: 0,
            readable: 0,
            cell: timeline.cell(),
            limiter: timeline.limited.then(|| Limiter::new(cell)),
            own: vec![0.0; BLOCK * cell],
        }
    }

    /// Goes to `sample` of the timeline. On a limited timeline the next
    /// [`Mixer::fill`] then mixes the 0.2 s before it too, which its gain
    /// depends on.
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

    /// The timeline's length when the mixer was made
    /// ([`Timeline::samples`]).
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
    pub fn fill(&mut self, out: &mut [f32]) -> usize {
        let end = self
            .samples
            .min(self.position.saturating_add(out.len() as u64));
        if self.readable < end {
            self.readable = readable(&self.parts, self.cell, self.position);
        }
        let count = end.min(self.readable).saturating_sub(self.position) as usize;
        let (sound, silence) = out.split_at_mut(count);
        silence.fill(0.0);
        let Mixer {
            parts,
            position,
            limiter,
            own,
            ..
        } = self;
        match limiter {
            Some(limiter) => limiter.fill(sound, |from, out| sum(parts, own, from, out)),
            None => {
                let mut from = *position;
                for block in sound.chunks_mut(own.len()) {
                    sum(parts, own, from, block);
                    from += block.len() as u64;
                }
            }
        }
        *position += count as u64;
        count
    }
}

/// The sum of `parts` from sample `from` on, in `out`, at most as long as
/// `own`, a work buffer.
fn sum(parts: &[Placed], own: &mut [f32], from: u64, out: &mut [f32]) {
    out.fill(0.0);
    let to = from + out.len() as u64;
    for part in parts {
        let (start, end) = (from.max(part.at), to.min(part.end()));
        if start >= end {
            continue;
        }
        let read = start - part.at;
        let count = (end - start) as usize;
        let sound = match &part.source {
            Source::Plan(planned) => {
                let own = &mut own[..count];
                planned.mix(read, own);
                &*own
            }
            Source::Audio { samples, .. } => &samples[read as usize..][..count],
        };
        for (to, sample) in out[(start - from) as usize..].iter_mut().zip(sound) {
            *to = (f64::from(*to) + f64::from(*sample) * part.gain) as f32;
        }
    }
}

impl fmt::Debug for Mixer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mixer")
            .field("sample_rate", &self.sample_rate)
            .field("parts", &self.parts)
            .field("samples", &self.samples)
            .field("position", &self.position)
            .field("limited", &self.limiter.is_some())
            .finish_non_exhaustive()
    }
}
