//! Where a part's samples come from: a plan or finished audio.

use core::fmt;
use std::sync::Arc;

use crate::error::Error;
use crate::plan::{Plan, Session, Track, mix};
use crate::timeline::slot::{Shared, Slot};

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
    /// `track`, checked and planned under `session`.
    pub(super) fn track(session: &Session, track: &Track) -> Result<Source, Error> {
        let plan = session.plan(track)?;
        let sounds = plan
            .clips()
            .iter()
            .map(|clip| Shared::of(clip.clone(), session.data().clone()))
            .collect();
        Ok(Source::Plan(Arc::new(Planned {
            plan: Arc::new(plan),
            sounds,
        })))
    }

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

    /// The sample its 0 falls on.
    pub(super) fn lead_in(&self) -> u64 {
        match self {
            Source::Plan(planned) => planned.plan.lead_in(),
            Source::Audio { .. } => 0,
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
