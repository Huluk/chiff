//! Level 2's last step: plans and finished audio on one time axis
//! ([`Timeline`]), read block by block ([`Mixer`]).

mod limiter;
mod mixer;
mod part;
#[cfg(test)]
mod tests;

pub use mixer::Mixer;
pub use part::Part;

use part::Source;

use crate::error::Error;
use crate::plan::check_gain;
use crate::renderer::Renderer;
use crate::signal::{from_db, peak_of};
use crate::time::{Micros, sample_at};

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Part>();
    send_sync::<Timeline>();
    send_sync::<Mixer>();
};

/// Samples [`Timeline::peak`] mixes at once.
const PEAK_BLOCK: usize = 4096;

/// A whole piece: its [`Part`]s on one time axis from 0, at one sample
/// rate, mono. It holds no samples of its own; a [`Mixer`] reads it, a
/// block at a time.
///
/// Where its sum goes above 0.89 (−1 dBFS) it is held there, unless
/// [`Timeline::unlimited`]: the gain falls to what the loudest sample of
/// a millisecond needs over the 5 ms before and rises back over 200 ms.
/// Everything else is untouched.
///
/// # Example
///
/// A harp's C4 and E4 against an accented click, one second in all:
///
/// ```
/// use std::collections::HashMap;
/// use std::sync::Arc;
///
/// use chiff::{
///     Event, Harp, Hit, Instrument, Metronome, Micros, Part, Pitch, Session, Sound, Strength,
///     Style, Timeline, Track, TrackNote,
/// };
///
/// let session = Session::new(48_000)?;
/// let half = Micros::from_millis(500);
/// let track = Track::new(
///     Instrument::Harp(Harp::default()),
///     Style::Strums,
///     vec![
///         Event::Note(TrackNote::new(Pitch::Key(60), Micros(0), half)),
///         Event::Note(TrackNote::new(Pitch::Key(64), half, half)),
///     ],
/// );
/// // Its clips rendered, then looked up by their ids.
/// let plan = session.plan(&track)?;
/// let mut renderer = session.renderer();
/// let mut kept: HashMap<_, Arc<[f32]>> = HashMap::new();
/// for clip in plan.clips() {
///     let samples = renderer.render_clip(clip)?.samples;
///     kept.insert(clip.id().clone(), samples.into());
/// }
/// let harp = Part::plan(plan, |clip| kept.get(clip.id()).cloned())?;
///
/// // Any finished audio is a part too.
/// let click = Hit::new(Instrument::Metronome(Metronome::default()));
/// let click = renderer.render(&Sound::Hit(click.strength(Strength::Accented)))?;
/// let click = Part::audio(click.samples, 48_000)?;
///
/// let mut timeline = Timeline::new(48_000)?;
/// timeline.add(harp)?;
/// timeline.add(click.at(half).gain_db(-3.0))?;
/// assert_eq!(timeline.samples(), 48_000);
///
/// let mut mixer = timeline.mixer();
/// let mut block = [0.0; 512];
/// let mut out = Vec::new();
/// loop {
///     let count = mixer.fill(&mut block);
///     if count == 0 {
///         break;
///     }
///     out.extend_from_slice(&block[..count]);
/// }
/// assert_eq!(out.len(), 48_000);
/// # Ok::<(), chiff::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Timeline {
    sample_rate: u32,
    limited: bool,
    parts: Vec<Placed>,
}

/// A part where it sounds.
#[derive(Debug, Clone)]
struct Placed {
    source: Source,
    at: u64,
    gain: f64,
}

impl Placed {
    /// The sample after its last; 0 for one of no samples.
    fn end(&self) -> u64 {
        match self.source.samples() {
            0 => 0,
            samples => self.at + samples,
        }
    }
}

impl Timeline {
    /// At `sample_rate` (8 000 to 192 000 Hz), without parts.
    pub fn new(sample_rate: u32) -> Result<Timeline, Error> {
        Renderer::new(sample_rate)?;
        Ok(Timeline {
            sample_rate,
            limited: true,
            parts: Vec::new(),
        })
    }

    /// The plain sum of its parts, which may go above full scale: for a
    /// caller that limits or measures it itself.
    pub fn unlimited(self) -> Timeline {
        Timeline {
            limited: false,
            ..self
        }
    }

    /// Adds `part`; parts are summed in the order they were added. Refused,
    /// `at` the parts added before it: a part at another sample rate
    /// ([`Error::InvalidSampleRate`], the part's), one starting before 0
    /// ([`Error::InvalidStart`]), and a gain not finite or above 48 dB
    /// ([`Error::InvalidGain`]).
    pub fn add(&mut self, part: Part) -> Result<(), Error> {
        let at = self.parts.len();
        let Part {
            source,
            start,
            gain_db,
        } = part;
        if source.sample_rate() != self.sample_rate {
            return Err(Error::InvalidSampleRate(source.sample_rate()));
        }
        if start.0 < 0 {
            return Err(Error::InvalidStart { start, at });
        }
        check_gain(gain_db, Some(at))?;
        self.parts.push(Placed {
            source,
            at: self.sample_at(start),
            gain: from_db(gain_db),
        });
        Ok(())
    }

    /// Its rate, that of its parts.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The sample a part at `time` starts on, to [`Mixer::seek`] to; 0 for a
    /// time before 0.
    pub fn sample_at(&self, time: Micros) -> u64 {
        sample_at(time, self.sample_rate)
    }

    /// Samples from 0 to the end of the part that ends last
    /// ([`crate::Plan::samples`] for a plan).
    pub fn samples(&self) -> u64 {
        self.parts.iter().map(Placed::end).max().unwrap_or(0)
    }

    /// A mixer at its start, of the parts it has now: parts added later are
    /// not heard in it. Mixers share the samples and may be read on any
    /// threads at once.
    pub fn mixer(&self) -> Mixer {
        Mixer::new(self)
    }

    /// The largest absolute sample a [`Timeline::mixer`] gives from 0 to the
    /// end, 0 without samples: after the peak limit, or for an
    /// [`Timeline::unlimited`] timeline of the plain sum, which may be above
    /// 1. It mixes the whole piece, block by block, and keeps none of it.
    pub fn peak(&self) -> f32 {
        let mut mixer = self.mixer();
        let mut block = [0.0f32; PEAK_BLOCK];
        let mut peak = 0f64;
        loop {
            let count = mixer.fill(&mut block);
            if count == 0 {
                return peak as f32;
            }
            peak = peak.max(peak_of(&block[..count]));
        }
    }
}
