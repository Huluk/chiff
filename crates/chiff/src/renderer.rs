//! [`Renderer`]: a sound checked ([`check`]) and handed to its model
//! ([`render`]).

use core::fmt;
use std::sync::Arc;

use crate::error::Error;
use crate::instrument::OrganStops;
use crate::plan::level_key;
use crate::sound::{Note, Sound};
use crate::synth::let_go::{Level, Levels};
use crate::time::Micros;

mod attack_point;
mod check;
mod render;
#[cfg(test)]
mod tests;

pub(crate) use check::{check_emphases, check_length, check_palm, check_vibrato};

/// Measured data from data packages, compiled into them, so `'static`.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {
    /// The organ's stops, from `chiff-organ`; `None`: no organ.
    pub organ: Option<&'static OrganStops>,
}

impl Data {
    pub fn organ(self, stops: &'static OrganStops) -> Data {
        Data { organ: Some(stops) }
    }
}

/// One mono sound at note loudness: −16 LUFS over the loudest 400 ms it has
/// where held long enough (a shorter note is as loud as the start of that
/// one, so quieter where its instrument builds up slowly), peak at most 0.89
/// (−1 dBFS). A note, a chord and a run sound on past their length for the
/// instrument's release (`doc/concepts.md`, "A note's length"). A hit comes
/// at hit loudness instead ([`crate::Hit`]), as long as the instrument's
/// hit.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Samples {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    /// The sample where the sound is let go, its length: its release
    /// follows from there. In a run and a track, where its last note is. 0 for a
    /// [`Sound::Release`], all the samples for a hit.
    pub held: usize,
    /// The sample where the time of a run or a track
    /// ([`crate::Session::render`]) starts: put this one, not the first,
    /// at the time it is to start at. Its first notes begin sooner, so that each
    /// is heard on time. 0 for any other sound, which begins at once:
    /// [`Renderer::attack_point`] tells when it is heard.
    pub lead_in: usize,
}

/// The longest a [`Sound::Release`] is on any instrument, and so the
/// longest a sound or a track with [`crate::NoteEnd::Release`] sounds past
/// where its last note is let go.
pub const MAX_RELEASE: Micros = Micros(2_000_000);

/// The longest note: a longer one is refused ([`Error::InvalidLength`]).
pub const MAX_NOTE: Micros = Micros(60_000_000);

/// The longest a clip is rendered: the longest note and past it as long as
/// what follows needs.
pub(crate) const MAX_RENDER: Micros = Micros(62_000_000);

/// The longest run, all its steps together.
pub(crate) const MAX_RUN: Micros = Micros(60_000_000);

/// Renders sounds at one sample rate. Holds its work buffers, so rendering
/// takes `&mut self`; clone one per thread (cheap: the buffers are not
/// copied).
pub struct Renderer {
    sample_rate: u32,
    data: Data,
    scratch: Scratch,
    levels: Option<Arc<Levels>>,
}

/// The work buffers of a [`Renderer`].
#[derive(Default)]
pub(crate) struct Scratch {
    pub(crate) values: Vec<f64>,
    /// The level of the note rendered last; before a release, that of its
    /// note, where known.
    pub(crate) level: Option<Level>,
    /// How many samples before its 0 the run rendered last starts.
    pub(crate) lead_in: usize,
}

impl Clone for Renderer {
    fn clone(&self) -> Renderer {
        Renderer {
            sample_rate: self.sample_rate,
            data: self.data.clone(),
            scratch: Scratch::default(),
            levels: self.levels.clone(),
        }
    }
}

/// Equal in sample rate and data; the work buffers do not count.
impl PartialEq for Renderer {
    fn eq(&self, other: &Renderer) -> bool {
        self.sample_rate == other.sample_rate && self.data == other.data
    }
}

impl fmt::Debug for Renderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Renderer")
            .field("sample_rate", &self.sample_rate)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

impl Renderer {
    /// A renderer at `sample_rate`, 8 000 to 192 000 Hz.
    pub fn new(sample_rate: u32) -> Result<Renderer, Error> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(Error::InvalidSampleRate(sample_rate));
        }
        Ok(Renderer {
            sample_rate,
            data: Data::default(),
            scratch: Scratch::default(),
            levels: None,
        })
    }

    pub fn with_data(self, data: Data) -> Renderer {
        Renderer { data, ..self }
    }

    /// Takes the levels of releases from `levels` where they are there,
    /// and keeps there those it finds: the samples are the same.
    pub(crate) fn with_levels(self, levels: Arc<Levels>) -> Renderer {
        Renderer {
            levels: Some(levels),
            ..self
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// What `render` gives, the level of `sound` in the scratch before
    /// where known, and kept after.
    pub(crate) fn levelled<T>(
        &mut self,
        sound: &Sound,
        render: impl FnOnce(&mut Renderer) -> T,
    ) -> T {
        let known = self
            .levels
            .clone()
            .map(|levels| (level_key(sound, self.sample_rate), levels));
        self.scratch.level = known.as_ref().and_then(|(key, levels)| levels.get(key));
        let rendered = render(self);
        if let (Some((key, levels)), Some(level)) = (known, self.scratch.level.take()) {
            levels.keep(key, level);
        }
        rendered
    }

    pub(crate) fn scratch(&mut self) -> &mut Scratch {
        &mut self.scratch
    }

    /// The work buffer loudness is measured in.
    pub(crate) fn weighted(&mut self) -> &mut Vec<f64> {
        &mut self.scratch.values
    }

    pub fn render(&mut self, sound: &Sound) -> Result<Samples, Error> {
        let mut samples = Vec::new();
        let held = self.append(sound, &mut samples)?;
        let lead_in = match sound {
            Sound::Run(_) => self.scratch.lead_in,
            _ => 0,
        };
        Ok(Samples {
            sample_rate: self.sample_rate,
            samples,
            held,
            lead_in,
        })
    }

    /// Appends the sound to `out`; returns how many samples it appended.
    /// On error, `out` is as before.
    pub fn render_into(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error> {
        let start = out.len();
        self.append(sound, out)?;
        Ok(out.len() - start)
    }

    /// Renders only the start of `note`, a flute's or a clarinet's, as a
    /// run keeps a tongued note that goes on: made as the start of a
    /// longer note and cut at its length, with no release and no tail;
    /// other instruments are `Unsupported` as tongued. For Tontreffer's
    /// cache of such starts; outside semver, it may change in any
    /// release.
    #[doc(hidden)]
    pub fn __render_start(&mut self, note: &Note) -> Result<Samples, Error> {
        let mut samples = Vec::new();
        self.render_wind_note(note, true, &mut samples)?;
        Ok(Samples {
            sample_rate: self.sample_rate,
            held: samples.len(),
            lead_in: 0,
            samples,
        })
    }
}
