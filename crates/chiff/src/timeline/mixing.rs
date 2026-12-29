//! The parts of a timeline summed for a [`Mixer`].

use core::fmt;

use crate::timeline::limiter::{BLOCK, Limiter};
use crate::timeline::placed::Placed;
use crate::timeline::progress::{limiter_cell, readable};
use crate::timeline::room::{Reverb, Wanted};
use crate::timeline::source::Source;
use crate::timeline::{Mixer, Timeline};

impl Mixer {
    pub(super) fn new(timeline: &Timeline) -> Mixer {
        let cell = limiter_cell(timeline.sample_rate);
        let room = timeline.room.as_ref();
        let most = room.map_or(BLOCK * cell, |room| room.tail.block);
        Mixer {
            sample_rate: timeline.sample_rate,
            channels: timeline.channels(),
            parts: timeline.parts.as_slice().into(),
            samples: timeline.samples(),
            position: 0,
            readable: 0,
            depth: timeline.depth(),
            reverb: room.map(|room| Reverb::new(room, timeline.channels())),
            limiter: timeline
                .limited
                .then(|| Limiter::new(cell, timeline.channels())),
            own: vec![0.0; most + timeline.delay() as usize],
        }
    }

    /// [`Mixer::fill`].
    pub(super) fn mix(&mut self, out: &mut [f32]) -> usize {
        let end = self.samples.min(
            self.position
                .saturating_add((out.len() / self.channels) as u64),
        );
        if self.readable < end {
            self.readable = readable(&self.parts, &self.depth, self.position);
        }
        let count = end.min(self.readable).saturating_sub(self.position) as usize;
        let (sound, silence) = out.split_at_mut(count * self.channels);
        silence.fill(0.0);
        let Mixer {
            sample_rate,
            channels,
            parts,
            position,
            limiter,
            reverb,
            own,
            ..
        } = self;
        let mut sum = |from: u64, out: &mut [f32]| match reverb {
            Some(reverb) => reverb.fill(from, out, |wanted, from, out| match wanted {
                Wanted::Sent => sum(parts, own, 1, from, out),
                Wanted::Direct => sum(parts, own, *channels, from, out),
            }),
            None => sum(parts, own, *channels, from, out),
        };
        match limiter {
            Some(limiter) => limiter.fill(sound, sum),
            None => {
                let mut from = *position;
                for block in sound.chunks_mut(BLOCK * limiter_cell(*sample_rate) * *channels) {
                    sum(from, block);
                    from += (block.len() / *channels) as u64;
                }
            }
        }
        *position += count as u64;
        count * *channels
    }
}

/// The sum of `parts` from sample `from` on, in `out`, whose `channels` take
/// turns; `own` is a work buffer, as long as one channel of `out` and the
/// latest side's delay. In one channel the parts are summed as in mono,
/// wherever they are panned.
fn sum(parts: &[Placed], own: &mut [f32], channels: usize, from: u64, out: &mut [f32]) {
    out.fill(0.0);
    let to = from + (out.len() / channels) as u64;
    for part in parts {
        // From where the latest side reads to where the earliest does.
        let late = if channels > 1 { part.delay() } else { 0 };
        let start = from.saturating_sub(late).max(part.at);
        let end = to.min(part.at + part.source.samples());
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
        let Some(sides) = part.sides.as_ref().filter(|_| channels > 1) else {
            let out = out[(start - from) as usize..].iter_mut();
            add(out, sound, part.gain);
            continue;
        };
        for (channel, side) in sides.iter().enumerate() {
            let at = start + side.delay;
            let gone = from.saturating_sub(at).min(count as u64);
            let still = at.saturating_sub(from);
            let out = out.iter_mut().skip(channel).step_by(channels);
            add(out.skip(still as usize), &sound[gone as usize..], side.gain);
        }
    }
}

/// Adds `sound` by `gain` to `out`, as far as both go.
fn add<'a>(out: impl Iterator<Item = &'a mut f32>, sound: &[f32], gain: f64) {
    for (to, sample) in out.zip(sound) {
        *to = (f64::from(*to) + f64::from(*sample) * gain) as f32;
    }
}

impl fmt::Debug for Mixer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mixer")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("parts", &self.parts)
            .field("samples", &self.samples)
            .field("position", &self.position)
            .field("limited", &self.limiter.is_some())
            .finish_non_exhaustive()
    }
}
