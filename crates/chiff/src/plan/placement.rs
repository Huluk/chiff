//! Where layers sound in a plan.

/// One layer sounding once in a plan; positions in samples of the plan.
///
/// Mixed by one formula (see [`crate::Plan`]). A field added later defaults
/// to a value that leaves the formula as it is, and a new behaviour takes
/// effect only through a new option of a part, so a caller's mixer stays
/// right.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Its layer: an index into [`crate::Plan::layers`].
    pub layer: usize,
    /// The plan's sample it starts on.
    pub at: u64,
    /// Where in the layer it starts.
    pub skip: Skip,
    /// How many samples it sounds at most.
    pub count: usize,
    /// Linear: the event's, the part's and the rules' gains in one.
    pub gain: f64,
    /// Its level at its start: 1, an accent, 0 to fade in.
    pub level: f64,
    /// Later levels, in the order of their `at`.
    pub glides: Vec<Glide>,
    /// How many of its last samples fade out by a raised cosine.
    pub fade_out: usize,
}

/// Where a placement starts reading its layer.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// At this sample.
    At(usize),
    /// At the first sample from `from` on, up to `within` later, where the
    /// layer rises through 0 (the sample before it below 0, it at 0 or
    /// above), else at `from`: the entry of a slurred note.
    RisingFrom { from: usize, within: usize },
}

impl Skip {
    /// The sample to start at in `layer`, its rendered samples.
    pub fn resolve(&self, layer: &[f32]) -> usize {
        match *self {
            Skip::At(at) => at,
            Skip::RisingFrom { from, within } => {
                let last = from
                    .saturating_add(within)
                    .min(layer.len().saturating_sub(1));
                (from.max(1)..=last)
                    .find(|&i| layer[i - 1] < 0.0 && layer[i] >= 0.0)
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

/// The part's sum fading out linearly from `from` over `over` samples,
/// silent after.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartFade {
    /// The plan's sample it starts on.
    pub from: u64,
    /// How many samples it takes.
    pub over: u64,
}
