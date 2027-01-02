//! Level 2: tracks planned into the level-1 sounds they need (clips)
//! and where each sounds (placements), mixed by a [`crate::Timeline`].

pub(crate) mod accent;
mod bowed;
mod clip;
#[cfg(test)]
mod expected;
pub(crate) mod hands;
pub(crate) mod harmony;
mod in_step;
pub(crate) mod legato;
mod loudness;
pub(crate) use loudness::Estimate;
mod melody;
pub(crate) mod mix;
pub(crate) mod ornaments;
mod pedal;
mod placement;
mod release;
pub(crate) mod rules;
mod run_tables;
mod runs;
mod session;
pub(crate) mod slurred;
#[cfg(test)]
mod tests;
pub(crate) mod together;
pub(crate) mod track;
mod tuning;

use core::ops::Range;

use crate::instrument::organ::swell::SwellBox;

pub use clip::{Clip, ClipId};
pub(crate) use clip::{held_samples, level_key};
pub use hands::split_hands;
pub(crate) use harmony::{articulation, attack_at};
pub use ornaments::{Ornament, play_ornaments};
pub(crate) use placement::{GoesOn, TrackFade};
pub use placement::{Placement, Skip};
pub(crate) use release::shortest_of;
pub(crate) use rules::{MIN_CLIP, check_gain, coda};
pub use session::Session;
pub(crate) use slurred::TOUCHING;
pub use track::{
    Event, Hand, Lead, NoteEnd, OnBeat, Pitch, Style, Track, TrackChord, TrackHit, TrackNote,
    Variation,
};
pub use tuning::{Tuning, TuningTable};

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Session>();
    send_sync::<Track>();
    send_sync::<Plan>();
    send_sync::<Clip>();
    send_sync::<ClipId>();
    send_sync::<Placement>();
    send_sync::<Tuning>();
};

/// A track checked and planned: its distinct clips and where each sounds.
/// Immutable, `Send + Sync`.
///
/// # The mix
///
/// What [`crate::Mixer`] keeps to. `out` is the track's own buffer of f32, zero at first; arithmetic in f64; `rise(x) = 0.5 − 0.5 cos(π x)`:
///
/// ```text
/// for p in placements, in order:
///     c = clip, or where p.goes_on = g, for i in 0..len(then), then the
///         clip g.clip, w = i < g.from ? 0
///                        : i < g.from + g.over ? rise((i − g.from) / g.over) : 1:
///         c[i] = f32(then[i] × w + (w < 1 ? clip[i] × (1 − w) : 0))
///     s = p.skip.find(c)
///     n = min(p.count, len(c) − s)
///     for j in 0..n:
///         left   = n − 1 − j
///         fading = left < p.fade_out ? rise(left / p.fade_out) : 1
///         level  = p.level
///         for g in p.glides, in order:
///             if j < g.at: break
///             level = j >= g.at + g.over ? g.to
///                   : level + (g.to − level) × rise((j − g.at) / g.over)
///         out[p.at + j] = f32(out[p.at + j] + c[s + j] × p.gain × level × fading)
/// if fade = the track's fade:
///     for i from fade.from on:
///         left = fade.from + fade.over − i
///         out[i] = f32(out[i] × (left ≤ 0 ? 0 : left / fade.over))
/// ```
///
/// The product is taken left to right; each sum is rounded to f32 into
/// `out`. A glide starts from the level the glides before it give at the
/// same sample. The track's fade multiplies the track's own sum: mix each
/// track apart, then add them. Any stretch is mixed from the placements
/// that sound in it ([`Plan::placements_in`]), the same as in the whole.
/// `fixtures/mix.txt` holds placements, clips and the samples this formula
/// gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    sample_rate: u32,
    clips: Vec<Clip>,
    placements: Vec<Placement>,
    /// The latest end of the placements up to each.
    ends: Vec<u64>,
    held: u64,
    lead_in: u64,
    fade_out: Option<TrackFade>,
    /// The organ's, where the session has its data.
    swell_box: Option<SwellBox>,
}

impl Plan {
    pub(crate) fn new(
        sample_rate: u32,
        clips: Vec<Clip>,
        placements: Vec<Placement>,
        held: u64,
        fade_out: Option<TrackFade>,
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
            clips,
            placements,
            ends,
            held,
            lead_in: 0,
            fade_out,
            swell_box: None,
        }
    }

    pub(crate) fn in_box(self, swell_box: Option<SwellBox>) -> Plan {
        Plan { swell_box, ..self }
    }

    pub(crate) fn swell_box(&self) -> Option<SwellBox> {
        self.swell_box
    }

    pub(crate) fn leading_in(self, lead_in: u64) -> Plan {
        Plan { lead_in, ..self }
    }

    /// The sample the track's 0 falls on: what sounds before it starts early to
    /// be heard on time.
    pub fn lead_in(&self) -> u64 {
        self.lead_in
    }

    /// The distinct clips, in the order of their first use.
    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// The session's rate, the clips' and the placements'.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Samples from 0 to the end of the last sound at most: a resolved
    /// [`Skip`] may end a placement earlier.
    pub fn samples(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    /// Samples from 0 to where the last note is let go: past it only its
    /// release sounds, up to [`Plan::samples`]. A hit is not held: where the
    /// last one ends.
    pub fn held(&self) -> u64 {
        self.held
    }

    /// Where the clips sound, in the order they are added: by `at`.
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// The placements that may sound in `range` (plan samples), in the
    /// order they are added: from the first that ends after its start to
    /// the last that starts before its end, so some of them may end
    /// before it; what mixing a stretch needs.
    pub fn placements_in(&self, range: Range<u64>) -> &[Placement] {
        self.placements.get(self.sounding(range)).unwrap_or(&[])
    }

    /// Where in [`Plan::placements`] those of [`Plan::placements_in`] are.
    pub(crate) fn sounding(&self, range: Range<u64>) -> Range<usize> {
        if range.is_empty() {
            return 0..0;
        }
        let first = self.ends.partition_point(|&end| end <= range.start);
        let last = self.placements.partition_point(|p| p.at < range.end);
        first..last.max(first)
    }

    /// The track's own fade-out ([`Track::fade_out_at`]), if any.
    pub fn fade_out(&self) -> Option<TrackFade> {
        self.fade_out
    }
}
