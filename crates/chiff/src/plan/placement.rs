//! Where clips sound in a plan.

/// One clip sounding once in a plan; positions in samples of the plan.
///
/// Mixed by one formula (see [`crate::Plan`]). A field added later defaults
/// to a value that leaves the formula as it is, and a new behaviour takes
/// effect only through a new option of a track, so a caller's mixer stays
/// right.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Its clip: an index into [`crate::Plan::clips`].
    pub clip: usize,
    /// The plan's sample it starts on.
    pub at: u64,
    /// Where in the clip it starts.
    pub skip: Skip,
    /// How many samples it sounds at most.
    pub count: usize,
    /// Linear: the event's, the track's and the rules' gains in one.
    pub gain: f64,
    /// Its level at its start: 1, an accent, 0 to fade in.
    pub level: f64,
    /// Later levels, in the order of their `at`.
    pub glides: Vec<Glide>,
    /// How many of its last samples fade out by a raised cosine.
    pub fade_out: usize,
    /// The clip it goes on as, if any: the start of a tongued note
    /// going on as the note of its own attack.
    pub goes_on: Option<GoesOn>,
    /// Whether it is the release of a note let go
    /// ([`crate::NoteEnd::Release`]), not a note: a caller that counts or
    /// levels notes by their placements passes over it. The formula is the
    /// same.
    pub release: bool,
}

/// Where a placement's clip goes on as another: from the clip's sample
/// `from`, the two crossfade by raised cosines over `over` samples, and
/// the placement reads the two so joined, as long as the other is.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoesOn {
    /// The clip it goes on as: an index into [`crate::Plan::clips`].
    pub clip: usize,
    /// The sample of both clips the crossfade starts on.
    pub from: usize,
    /// How many samples it takes, within the first clip.
    pub over: usize,
}

/// Where a placement starts reading its clip.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// At this sample.
    At(usize),
    /// At the first sample from `from` on, up to `within` later, where the
    /// clip rises through 0 (the sample before it below 0, it at 0 or
    /// above), else at `from`: the entry of a slurred note.
    RisingFrom { from: usize, within: usize },
}

impl Skip {
    /// The sample to start at in `clip`, its rendered samples.
    pub fn resolve(&self, clip: &[f32]) -> usize {
        self.find(clip.len(), |i| clip[i])
    }

    /// The sample to start at in a clip of `len` samples, each given by `at`.
    pub(crate) fn find(&self, len: usize, at: impl Fn(usize) -> f32) -> usize {
        match *self {
            Skip::At(at) => at,
            Skip::RisingFrom { from, within } => {
                let last = from.saturating_add(within).min(len.saturating_sub(1));
                (from.max(1)..=last)
                    .find(|&i| at(i - 1) < 0.0 && at(i) >= 0.0)
                    .unwrap_or(from)
            }
        }
    }
}

/// A change of level within a placement: from its own sample `at` on
/// (counted from its first sample, so negative: before it starts), by a
/// raised cosine to `to` over `over` samples.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    /// The placement's sample it starts on.
    pub at: i64,
    /// How many samples it takes; 0: at once.
    pub over: usize,
    /// The level it ends at.
    pub to: f64,
}

/// The track's sum fading out linearly from `from` over `over` samples,
/// silent after.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackFade {
    /// The plan's sample it starts on.
    pub from: u64,
    /// How many samples it takes.
    pub over: u64,
}
