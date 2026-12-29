//! What sounds on a timeline: a track or finished audio.

use std::sync::Arc;

use crate::error::Error;
use crate::plan::{Session, Track};
use crate::time::Micros;
use crate::timeline::source::Source;

/// One thing that sounds on a [`crate::Timeline`]: a performer's track,
/// rendered by the timeline, or finished audio, from its start on and at its
/// gain. Fixed in time: it knows no beats, and another tempo is another
/// part. A clone shares the samples, so a caller may keep its parts and
/// build another timeline of some of them (a track muted, say).
#[derive(Debug, Clone)]
pub struct Part {
    pub(super) source: Source,
    pub(super) start: Micros,
    pub(super) gain_db: f64,
    pub(super) pan: f64,
}

impl Part {
    /// `track`, checked and tuned under `session`; nothing is rendered
    /// yet ([`crate::Timeline::render_next`]).
    pub fn track(session: &Session, track: &Track) -> Result<Part, Error> {
        Ok(Part::of(Source::track(session, track)?))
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

    fn of(source: Source) -> Part {
        Part {
            source,
            start: Micros(0),
            gain_db: 0.0,
            pan: 0.0,
        }
    }

    /// From `start` on the timeline on, 0 by default: a track's 0 falls
    /// there.
    pub fn at(self, start: Micros) -> Part {
        Part { start, ..self }
    }

    /// Louder by `gain_db`, at most 48; 0 by default.
    pub fn gain_db(self, gain_db: f64) -> Part {
        Part { gain_db, ..self }
    }

    /// From −1, wholly to the left, over 0, the middle and the default, to 1,
    /// wholly to the right; how far that is a [`crate::Stereo`] says. Heard
    /// on a timeline in stereo alone ([`crate::Timeline::stereo`]).
    pub fn pan(self, pan: f64) -> Part {
        Part { pan, ..self }
    }

    /// Where it starts ([`Part::at`]).
    pub fn start(&self) -> Micros {
        self.start
    }

    /// Its gain in dB ([`Part::gain_db`]).
    pub fn gain(&self) -> f64 {
        self.gain_db
    }

    /// How many samples it has at most, from its own start to the end of its
    /// last sound.
    pub fn samples(&self) -> u64 {
        self.source.samples()
    }

    /// How many samples before its 0 it starts, so that its first notes are heard
    /// on time: 0:00 of its track falls on this sample of it. 0 for finished
    /// audio.
    pub fn lead_in(&self) -> u64 {
        self.source.lead_in()
    }

    /// How many samples, from its own start, until its last note is let go:
    /// past it only its release sounds. A hit is not held: where the last one
    /// ends. All of finished audio, which has no notes.
    pub fn held(&self) -> u64 {
        self.source.held()
    }

    /// Its session's rate, or the one given with its audio.
    pub fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
}
