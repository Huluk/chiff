//! What sounds on a timeline: a track, a plan with its clips, or finished
//! audio.

use core::fmt;
use std::sync::Arc;

use crate::error::Error;
use crate::plan::mix;
use crate::plan::{Clip, Plan, Session, Track};
use crate::time::Micros;
use crate::timeline::slot::{Shared, Slot};

/// One thing that sounds on a [`crate::Timeline`]: a performer's track,
/// rendered by the timeline or planned and rendered before, or finished
/// audio, from its start on and at its gain. Fixed in time: it knows no
/// beats, and another tempo is another plan. A clone shares the samples, so a caller may keep its parts
/// and build another timeline of some of them (a track muted, say).
#[derive(Debug, Clone)]
pub struct Part {
    pub(super) source: Source,
    pub(super) start: Micros,
    pub(super) gain_db: f64,
}

impl Part {
    /// `track`, checked and planned under `session` as
    /// [`Session::plan`] does; nothing is rendered yet
    /// ([`crate::Timeline::render_next`]).
    pub fn track(session: &Session, track: &Track) -> Result<Part, Error> {
        let plan = session.plan(track)?;
        let sounds = plan
            .clips()
            .iter()
            .map(|clip| Shared::of(clip.clone(), session.data().clone()))
            .collect();
        Ok(Part::of(Source::Plan(Arc::new(Planned {
            plan: Arc::new(plan),
            sounds,
        }))))
    }

    /// `plan` with its clips, each looked up once by `samples`, in the
    /// order of [`Plan::clips`]: rendered before
    /// ([`crate::Renderer::render_clip`]) and kept, by its [`Clip::id`]
    /// say. None, or fewer samples than [`Clip::samples`], is an
    /// [`Error::InvalidClip`]; more (a longer render of the id) are fine.
    /// They must be finite, as chiff renders them, which is not checked.
    pub fn plan(
        plan: Plan,
        mut samples: impl FnMut(&Clip) -> Option<Arc<[f32]>>,
    ) -> Result<Part, Error> {
        let sounds = plan
            .clips()
            .iter()
            .enumerate()
            .map(|(at, clip)| match samples(clip) {
                Some(given) if given.len() >= clip.samples() => Ok(Shared::given(given)),
                given => Err(Error::InvalidClip {
                    at,
                    samples: given.map_or(0, |given| given.len()),
                }),
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Part::of(Source::Plan(Arc::new(Planned {
            plan: Arc::new(plan),
            sounds,
        }))))
    }

    /// Finished audio, wherever it is from: mono, full scale at ±1, at
    /// `sample_rate`, which must be the timeline's. It sounds whole and as
    /// loud as it is: chiff neither resamples nor levels it. A sample that
    /// is NaN or an infinity is an [`Error::InvalidAudio`]. An `Arc` is
    /// shared, anything else copied into one: for a sound placed many times,
    /// clone the part.
    pub fn audio(samples: impl Into<Arc<[f32]>>, sample_rate: u32) -> Result<Part, Error> {
        let samples = samples.into();
        if let Some(at) = samples.iter().position(|sample| !sample.is_finite()) {
            return Err(Error::InvalidAudio { at });
        }
        Ok(Part::of(Source::Audio {
            samples,
            sample_rate,
        }))
    }

    pub(super) fn of(source: Source) -> Part {
        Part {
            source,
            start: Micros(0),
            gain_db: 0.0,
        }
    }

    /// From `start` on the timeline on, 0 by default: a plan's 0 falls
    /// there.
    pub fn at(self, start: Micros) -> Part {
        Part { start, ..self }
    }

    /// Louder by `gain_db`, at most 48; 0 by default.
    pub fn gain_db(self, gain_db: f64) -> Part {
        Part { gain_db, ..self }
    }

    /// Where it starts ([`Part::at`]).
    pub fn start(&self) -> Micros {
        self.start
    }

    /// Its gain in dB ([`Part::gain_db`]).
    pub fn gain(&self) -> f64 {
        self.gain_db
    }

    /// How many samples it has, from its own start
    /// ([`Plan::samples`] for a plan).
    pub fn samples(&self) -> u64 {
        self.source.samples()
    }

    /// How many samples, from its own start, until its last note is let go:
    /// past it only its release sounds ([`Plan::held`] for a plan). All of
    /// finished audio, which has no notes.
    pub fn held(&self) -> u64 {
        self.source.held()
    }

    /// Its plan's rate, or the one given with its audio.
    pub fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
}

#[derive(Clone)]
pub(super) enum Source {
    Plan(Arc<Planned>),
    Audio {
        samples: Arc<[f32]>,
        sample_rate: u32,
    },
}

#[derive(Clone)]
pub(super) struct Planned {
    pub(super) plan: Arc<Plan>,
    /// Of each of its clips.
    pub(super) sounds: Vec<Shared>,
}

impl Source {
    pub(super) fn sounds(&self) -> &[Shared] {
        match self {
            Source::Plan(planned) => &planned.sounds,
            Source::Audio { .. } => &[],
        }
    }

    pub(super) fn sample_rate(&self) -> u32 {
        match self {
            Source::Plan(planned) => planned.plan.sample_rate(),
            Source::Audio { sample_rate, .. } => *sample_rate,
        }
    }

    pub(super) fn samples(&self) -> u64 {
        match self {
            Source::Plan(planned) => planned.plan.samples(),
            Source::Audio { samples, .. } => samples.len() as u64,
        }
    }

    pub(super) fn held(&self) -> u64 {
        match self {
            Source::Plan(planned) => planned.plan.held(),
            Source::Audio { samples, .. } => samples.len() as u64,
        }
    }
}

impl Planned {
    /// The plan's samples from `from` on, mixed into `out` in place of what
    /// it holds.
    pub(super) fn mix(&self, from: u64, out: &mut [f32]) {
        out.fill(0.0);
        for p in self.plan.placements_in(from..from + out.len() as u64) {
            let extent = mix::extent(p, &self.sounds);
            mix::add(p, extent, &self.sounds, from, out);
        }
        if let Some(fade) = self.plan.fade_out() {
            mix::fade_out(fade, from, out);
        }
    }

    /// Of the sounds `wanted` and still to be heard from `from` on, the one
    /// heard first, and the sample it starts on.
    pub(super) fn soonest(
        &self,
        from: u64,
        wanted: impl Fn(&Slot) -> bool,
    ) -> Option<(u64, &Slot)> {
        self.plan
            .placements_in(from..u64::MAX)
            .iter()
            .filter(|p| p.at + p.count as u64 > from)
            .find_map(|p| {
                let then = p.goes_on.map(|on| on.clip);
                [Some(p.clip), then]
                    .into_iter()
                    .flatten()
                    .map(|clip| &*self.sounds[clip].0)
                    .find(|slot| wanted(slot))
                    .map(|slot| (p.at, slot))
            })
    }
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Source::Plan(_) => "Plan",
            Source::Audio { .. } => "Audio",
        };
        f.debug_struct(name)
            .field("sample_rate", &self.sample_rate())
            .field("samples", &self.samples())
            .finish_non_exhaustive()
    }
}
