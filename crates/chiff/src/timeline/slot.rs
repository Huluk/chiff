//! The sounds of a timeline, each rendered once, on any thread, and read by
//! its mixers without a lock.

use core::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::error::Error;
use crate::plan::Clip;
use crate::renderer::{Data, Renderer};
use crate::synth::let_go::Levels;

/// One sound: given rendered, or rendered here ([`Slot::render`]).
pub(super) struct Slot {
    clip: Option<(Clip, Data)>,
    taken: AtomicBool,
    samples: OnceLock<Arc<[f32]>>,
}

/// A [`Slot`] as the parts it sounds in hold it; read as its samples, none
/// before it is rendered.
#[derive(Clone)]
pub(super) struct Shared(pub(super) Arc<Slot>);

impl AsRef<[f32]> for Shared {
    fn as_ref(&self) -> &[f32] {
        self.0.samples.get().map_or(&[], |samples| samples)
    }
}

impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sound")
            .field("clip", &self.0.clip().map(Clip::id))
            .field("rendered", &self.0.is_rendered())
            .finish()
    }
}

impl Shared {
    pub(super) fn given(samples: Arc<[f32]>) -> Shared {
        Shared(Arc::new(Slot {
            clip: None,
            taken: AtomicBool::new(true),
            samples: OnceLock::from(samples),
        }))
    }

    pub(super) fn of(clip: Clip, data: Data) -> Shared {
        Shared(Arc::new(Slot {
            clip: Some((clip, data)),
            taken: AtomicBool::new(false),
            samples: OnceLock::new(),
        }))
    }

    pub(super) fn is(&self, other: &Shared) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Slot {
    pub(super) fn clip(&self) -> Option<&Clip> {
        self.clip.as_ref().map(|(clip, _)| clip)
    }

    pub(super) fn is_rendered(&self) -> bool {
        self.samples.get().is_some()
    }

    /// Whether it is rendered or being rendered.
    pub(super) fn is_taken(&self) -> bool {
        self.taken.load(Ordering::Acquire)
    }

    /// Whether it can stand in for `other`, of the same id: as long, or
    /// longer where a longer render of the sound starts the same.
    pub(super) fn serves(&self, other: &Slot) -> bool {
        let (Some((clip, data)), Some((asked, asked_of))) = (&self.clip, &other.clip) else {
            return false;
        };
        let alike = match (data.organ, asked_of.organ) {
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        alike
            && (clip.samples() == asked.samples()
                || clip.samples() > asked.samples() && clip.starts_alike())
    }

    /// Renders it, unless another thread has begun to: then false.
    pub(super) fn render(&self, levels: &Arc<Levels>) -> Result<bool, Error> {
        let Some((clip, data)) = &self.clip else {
            return Ok(false);
        };
        if self.taken.swap(true, Ordering::AcqRel) {
            return Ok(false);
        }
        // Where rendering fails or panics, it is there to take again.
        let free = Free(self);
        let samples = Renderer::new(clip.sample_rate())?
            .with_data(data.clone())
            .with_levels(levels.clone())
            .render_clip(clip)?
            .samples;
        let _ = self.samples.set(samples.into());
        drop(free);
        Ok(true)
    }
}

struct Free<'a>(&'a Slot);

impl Drop for Free<'_> {
    fn drop(&mut self) {
        if !self.0.is_rendered() {
            self.0.taken.store(false, Ordering::Release);
        }
    }
}
