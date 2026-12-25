//! Level 2: tracks planned into the level-1 sounds they need (clips)
//! and where each sounds (placements), mixed by the caller or by a
//! [`crate::Timeline`].

mod accent;
mod bass;
mod clip;
#[cfg(test)]
mod expected;
mod expression;
mod hands;
mod harmony;
mod left_hand;
mod loudness;
pub(crate) use loudness::Estimate;
mod melody;
pub(crate) mod mix;
mod ornaments;
mod pedal;
mod placement;
mod release;
mod rubato;
mod rules;
mod session;
#[cfg(test)]
mod tests;
mod track;
mod tuning;
mod voices;

use core::ops::Range;

pub use clip::{Clip, ClipId};
pub(crate) use clip::{held_samples, level_key};
pub use expression::improvise_expression;
pub use hands::split_hands;
pub use left_hand::{Bars, Figure, improvise_left_hand};
pub use ornaments::{Ornament, OrnamentStyle, improvise_ornaments, play_ornaments};
pub use placement::{Glide, GoesOn, Placement, Skip, TrackFade};
pub(crate) use release::shortest_of;
pub use rubato::{Rubato, RubatoStyle, improvise_rubato};
pub(crate) use rules::{MIN_CLIP, check_gain, coda};
pub use session::Session;
pub use track::{
    Event, Hand, Lead, NoteEnd, Pitch, Style, Track, TrackChord, TrackHit, TrackNote, Variation,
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
/// The contract every mixer keeps, the caller's and [`crate::Mixer`]. `out` is the track's own buffer
/// of f32, zero at first; arithmetic in f64; `rise(x) = 0.5 − 0.5 cos(π x)`:
///
/// ```text
/// for p in placements, in order:
///     c = clip, or where p.goes_on = g, for i in 0..len(then), then the
///         clip g.clip, w = i < g.from ? 0
///                        : i < g.from + g.over ? rise((i − g.from) / g.over) : 1:
///         c[i] = f32(then[i] × w + (w < 1 ? clip[i] × (1 − w) : 0))
///     s = p.skip.resolve(c)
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
/// `fixtures/mix.txt` in the crate holds placements, clips and the samples
/// this formula gives (`doc/planner.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    sample_rate: u32,
    clips: Vec<Clip>,
    placements: Vec<Placement>,
    /// The latest end of the placements up to each.
    ends: Vec<u64>,
    held: u64,
    fade_out: Option<TrackFade>,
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
            fade_out,
        }
    }

    /// About how loud the track is, in LUFS over its loudest 400 ms, before
    /// anything is rendered; negative infinity where nothing sounds. A
    /// single line comes within about 1 dB, chords and two hands within
    /// about 2 dB: what notes with partials in common add or take away is
    /// not known here. [`crate::Timeline::measure`] gives it once rendered.
    pub fn loudness(&self) -> f64 {
        loudness::of(self)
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
    /// release sounds, up to [`Plan::samples`]. What comes next in time, a
    /// repeat of the piece, say, starts here. A hit is not held: where the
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
    /// before it; what a caller mixing a stretch needs.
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
