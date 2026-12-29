//! A timeline's sum with the room's tail, a block at a time.
//!
//! Blocks start at multiples of their length, whatever is asked for, and
//! each is worked out from the sum over the tail's length before it alone:
//! so samples are the same from any start.

use std::sync::Arc;

use super::tail::Spectra;
use super::{Ringing, Tail};

/// What a sum is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::timeline) enum Wanted {
    /// All parts in one, wherever they are panned: what the room takes up.
    Sent,
    /// The sum as it is without a room.
    Direct,
}

#[derive(Clone)]
pub(in crate::timeline) struct Reverb {
    tail: Arc<Tail>,
    channels: usize,
    dry: f64,
    wet: f64,
    /// The spectra of the last blocks sent, each with the block before it, as
    /// many as the tail has, block `b` in place `b` modulo their number.
    spectra: Spectra,
    /// The last block sent and the one before it.
    sent: Vec<f32>,
    /// The number of the last block sent.
    last: Option<u64>,
    /// The block mixed last, and its number.
    mixed: Vec<f32>,
    now: Option<u64>,
    /// Work buffers: the spectra of what comes back on each side, and samples.
    rung: [Spectra; 2],
    work: [Vec<f64>; 2],
    own: Vec<f64>,
}

impl Reverb {
    pub(in crate::timeline) fn new(room: &Ringing, channels: usize) -> Reverb {
        let tail = room.tail.clone();
        let (block, half) = (tail.block, tail.half());
        Reverb {
            channels,
            dry: room.dry,
            // A part in the middle is as much quieter on each side.
            wet: room.wet / (channels as f64).sqrt(),
            spectra: Spectra::new(tail.blocks() * half),
            sent: vec![0.0; 2 * block],
            last: None,
            mixed: vec![0.0; block * channels],
            now: None,
            rung: [Spectra::new(half), Spectra::new(half)],
            work: [vec![0.0; 2 * block], vec![0.0; 2 * block]],
            own: vec![0.0; 2 * block],
            tail,
        }
    }

    /// The sum with its room from sample `from` on; `sum` gives what is
    /// [`Wanted`] of it from a sample on, one block at most.
    pub(in crate::timeline) fn fill(
        &mut self,
        mut from: u64,
        mut out: &mut [f32],
        mut sum: impl FnMut(Wanted, u64, &mut [f32]),
    ) {
        let block = self.tail.block;
        while !out.is_empty() {
            let now = from / block as u64;
            if self.now != Some(now) {
                self.mix(now, &mut sum);
            }
            let at = (from % block as u64) as usize * self.channels;
            let count = out.len().min(self.mixed.len() - at);
            let (filled, rest) = out.split_at_mut(count);
            filled.copy_from_slice(&self.mixed[at..][..count]);
            from += (count / self.channels) as u64;
            out = rest;
        }
    }

    /// Mixes block `now`.
    fn mix(&mut self, now: u64, sum: &mut impl FnMut(Wanted, u64, &mut [f32])) {
        let (block, blocks) = (self.tail.block, self.tail.blocks() as u64);
        let first = (now + 1).saturating_sub(blocks);
        let next = self.last.filter(|&last| last < now).map(|last| last + 1);
        let from = match next {
            Some(next) if next >= first => next,
            _ => {
                match first.checked_sub(1) {
                    Some(b) => sum(Wanted::Sent, b * block as u64, &mut self.sent[block..]),
                    None => self.sent.fill(0.0),
                }
                first
            }
        };
        for b in from..=now {
            self.sent.copy_within(block.., 0);
            sum(Wanted::Sent, b * block as u64, &mut self.sent[block..]);
            self.transform((b % blocks) as usize);
        }
        self.last = Some(now);
        self.ring(now, first);
        if self.channels == 1 {
            self.mixed.copy_from_slice(&self.sent[block..]);
        } else {
            sum(Wanted::Direct, now * block as u64, &mut self.mixed);
        }
        let wet = self.wet / (2 * block) as f64;
        for (channel, room) in self.work.iter().enumerate().take(self.channels) {
            let out = self.mixed.iter_mut().skip(channel).step_by(self.channels);
            for (to, room) in out.zip(&room[block..]) {
                *to = (f64::from(*to) * self.dry + room * wet) as f32;
            }
        }
        self.now = Some(now);
    }

    /// Puts the spectrum of `sent` in `place`.
    fn transform(&mut self, place: usize) {
        for (to, &sample) in self.own.iter_mut().zip(&self.sent) {
            *to = f64::from(sample);
        }
        let to = &mut self.spectra;
        self.tail.fft.spectrum(&self.own, &mut self.work, to, place);
    }

    /// What comes back in block `now` of those from `first` on, the second half
    /// of each side of `work`.
    fn ring(&mut self, now: u64, first: u64) {
        let half = self.tail.half();
        for rung in &mut self.rung {
            rung.re.fill(0.0);
            rung.im.fill(0.0);
        }
        let sides = self.tail.sides.iter().zip(&mut self.rung);
        for (tail, rung) in sides.take(self.channels) {
            for (i, b) in (first..=now).rev().enumerate() {
                let place = (b % self.tail.blocks() as u64) as usize * half;
                let count = self.tail.ringing[i];
                let (a, b) = (&self.spectra.re[place..], &self.spectra.im[place..]);
                let (a, b) = (&a[..count], &b[..count]);
                let (c, d) = (&tail.re[i * half..], &tail.im[i * half..]);
                let (c, d) = (&c[..count], &d[..count]);
                let (re, im) = (&mut rung.re[..count], &mut rung.im[..count]);
                for k in 0..count {
                    re[k] += a[k] * c[k] - b[k] * d[k];
                    im[k] += a[k] * d[k] + b[k] * c[k];
                }
            }
        }
        let [left, right] = &self.rung;
        self.tail.fft.samples(left, right, &mut self.work);
    }
}
