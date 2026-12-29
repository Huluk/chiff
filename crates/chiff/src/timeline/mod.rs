//! Level 2's last step: tracks and finished audio on one time axis
//! ([`Timeline`]), rendered while it plays and read block by block
//! ([`Mixer`]).

mod mixer;
mod part;
pub(crate) mod room;
mod stereo;

// What does the work, private to this module.
mod add;
mod level;
mod limiter;
mod mixing;
mod placed;
mod progress;
mod sides;
mod slot;
mod source;
#[cfg(test)]
mod tests;

pub use mixer::Mixer;
pub use part::Part;
pub use room::{Room, RoomKind};
pub use stereo::Stereo;

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::Error;
use crate::plan::ClipId;
use crate::renderer::Renderer;
use crate::synth::let_go::Levels;
use crate::time::{Micros, sample_from};
use placed::Placed;
use progress::readable;
use room::Ringing;
use slot::Shared;

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Part>();
    send_sync::<Timeline>();
    send_sync::<Mixer>();
};

/// A whole piece: its [`Part`]s on one time axis from 0, at one sample
/// rate, mono unless asked for in stereo ([`Timeline::stereo`]). It mixes
/// nothing itself; a [`Mixer`] reads it, a block at a time.
///
/// Tracks ([`Part::track`]) are rendered by [`Timeline::render_next`], a
/// sound at a time and the one needed soonest first, so that a piece can
/// start long before all of it is there: call it in a loop on threads of
/// your own, and start playing once [`Timeline::ready`] is far enough
/// ahead. A sound that several notes or tracks have in common is rendered
/// once.
///
/// Where its sum goes above 0.89 (−1 dBFS) it is held there, unless
/// [`Timeline::unlimited`]: the gain falls to what the loudest sample of
/// a millisecond needs over the 5 ms before and rises back over 200 ms.
/// Everything else is untouched.
///
/// # Example
///
/// A harp's C4 and E4 against an accented click, one second and the last
/// note's release of 0.3 s:
///
/// ```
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
/// let harp = Part::track(&session, &track)?;
///
/// // Any finished audio is a part too.
/// let click = Hit::new(Instrument::Metronome(Metronome::default()));
/// let click = session.renderer().render(&Sound::Hit(click.strength(Strength::Accented)))?;
/// let click = Part::audio(click.samples, 48_000)?;
///
/// let mut timeline = Timeline::new(48_000)?;
/// timeline.add(harp)?;
/// timeline.add(click.at(half).gain_db(-3.0))?;
/// // The first notes begin a little before 0:00, to be heard on time.
/// let lead_in = timeline.lead_in();
/// assert_eq!(timeline.held(), lead_in + 48_000);
/// while timeline.render_next(0)? {}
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
/// assert_eq!(out.len() as u64, timeline.samples());
/// # Ok::<(), chiff::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Timeline {
    sample_rate: u32,
    limited: bool,
    stereo: Option<Stereo>,
    room: Option<Ringing>,
    parts: Vec<Placed>,
    lead_in: u64,
    /// The sounds to render, those of its parts and of a timeline it was
    /// made from ([`Timeline::sharing`]).
    sounds: HashMap<ClipId, Vec<Shared>>,
    levels: Arc<Levels>,
}

/// How loud a timeline is ([`Timeline::measure`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Of its loudest 400 ms, in LUFS (ITU-R BS.1770, ungated), negative
    /// infinity for silence. Every note of chiff's is at −16 by itself.
    pub loudest: f64,
    /// Its highest sample in dB, 0 at full scale.
    pub peak: f64,
}

impl Timeline {
    /// At `sample_rate` (8 000 to 192 000 Hz), without parts.
    pub fn new(sample_rate: u32) -> Result<Timeline, Error> {
        Renderer::new(sample_rate)?;
        Ok(Timeline {
            sample_rate,
            limited: true,
            stereo: None,
            room: None,
            parts: Vec::new(),
            lead_in: 0,
            sounds: HashMap::new(),
            levels: Arc::default(),
        })
    }

    /// Without parts, at the rate of `other`, limited or not, in stereo or
    /// not and in its room if any; tracks added to it take the sounds they
    /// have in common with those of `other` from there, rendered or not. For what is built anew with
    /// little changed: a track muted or at another gain, another range of
    /// bars.
    pub fn sharing(other: &Timeline) -> Timeline {
        Timeline::with_sounds_of(other)
    }

    /// The plain sum of its parts, which may go above full scale: for a
    /// caller that limits or measures it itself.
    pub fn unlimited(self) -> Timeline {
        Timeline {
            limited: false,
            ..self
        }
    }

    /// In stereo, its parts where their [`Part::pan`] puts them. A
    /// [`Mixer::fill`] then gives a left and a right sample in turns; lengths
    /// and places in the piece stay in samples of one side. A part is as loud
    /// as in mono, wherever it is, by [`Timeline::estimate`] and
    /// [`Timeline::measure`], which add the power of both sides: one in the
    /// middle is 3 dB lower on each side than its mono samples. One gain holds
    /// the peaks of both sides. Refused: [`Error::InvalidStereo`].
    ///
    /// ```
    /// use chiff::{Part, Stereo, Timeline};
    ///
    /// let mut timeline = Timeline::new(48_000)?.stereo(Stereo::default())?;
    /// timeline.add(Part::audio([0.5; 480], 48_000)?.pan(-0.5))?;
    /// let mut block = [0.0; 2 * 480];
    /// assert_eq!(timeline.mixer().fill(&mut block), 2 * 480);
    /// let (left, right) = (block[400], block[401]);
    /// assert!(left > right);
    /// # Ok::<(), chiff::Error>(())
    /// ```
    pub fn stereo(mut self, stereo: Stereo) -> Result<Timeline, Error> {
        stereo.check()?;
        self.stereo = Some(stereo);
        for part in &mut self.parts {
            part.place(self.stereo);
        }
        Ok(self)
    }

    /// In `room`, none for no room, as it is at first. What comes back from
    /// the room is added before the peak limit, in stereo with another sound
    /// on each side, and in mono once. The parts are turned down a little for
    /// it, so that a held note stays about as loud, while short ones get
    /// quieter; [`Timeline::measure`] counts the room in,
    /// [`Timeline::estimate`] does not. The timeline is longer by as much as
    /// the room rings on ([`Timeline::samples`]), but not
    /// [`Timeline::held`]. Refused: [`Error::InvalidRoom`].
    ///
    /// It takes some 10 ms, less where the timeline is in a room of this kind
    /// already; and a [`Mixer`] goes on working in blocks of 16 to 32 ms, a
    /// sound rendered counting once the block it starts in can be mixed.
    /// After a [`Mixer::seek`] the next [`Mixer::fill`] also mixes what the
    /// room still rings with, some 1.5 to 3.5 s.
    pub fn room(mut self, room: impl Into<Option<Room>>) -> Result<Timeline, Error> {
        self.ring(room.into())?;
        Ok(self)
    }

    /// Adds `part`; parts are summed in the order they were added. Refused,
    /// `at` the parts added before it: a part at another sample rate
    /// ([`Error::InvalidSampleRate`], the part's), one starting before 0
    /// ([`Error::InvalidStart`]), a gain not finite or above 48 dB
    /// ([`Error::InvalidGain`]), and a pan not in −1..=1
    /// ([`Error::InvalidPan`]).
    pub fn add(&mut self, part: Part) -> Result<(), Error> {
        self.place(part)
    }

    /// Renders one sound: of those not rendered yet, nor being rendered on
    /// another thread, the one needed first when playing from sample `from`
    /// on. Gives false where there is none, though other threads may still
    /// be at theirs. What sounds only before `from` is left out.
    ///
    /// Meant to be called in a loop, on one thread or on several at once,
    /// but not on the audio thread: a sound takes some milliseconds. After
    /// an error, or a panic, the sound is there to be rendered again.
    pub fn render_next(&self, from: u64) -> Result<bool, Error> {
        self.render_soonest(from)
    }

    /// The sample up to which a [`Mixer`] that starts at `from` can be read
    /// now without stopping short, at most [`Timeline::samples`]; `from`
    /// where it cannot start yet.
    pub fn ready(&self, from: u64) -> u64 {
        readable(&self.parts, &self.depth(), from)
            .min(self.samples())
            .max(from)
    }

    /// About how loud it is, before anything is rendered: the loudness of its
    /// loudest 400 ms in LUFS, negative infinity for silence. Taken from the
    /// notes of all its tracks at once, each as chiff's notes sound in
    /// general, and from finished audio as it is; how far it is off is in
    /// `doc/timeline.md`. The peak limit is not counted in.
    /// [`Timeline::measure`] gives it once rendered.
    pub fn estimate(&self) -> f64 {
        self.estimated()
    }

    /// How loud it is, as a mixer gives it; none before all of it is
    /// rendered ([`Timeline::estimate`] until then). It mixes the whole, so
    /// not on the audio thread.
    pub fn measure(&self) -> Option<Loudness> {
        self.measured()
    }

    /// 1, or 2 in stereo ([`Timeline::stereo`]).
    pub fn channels(&self) -> usize {
        1 + usize::from(self.stereo.is_some())
    }

    /// Its rate, that of its parts.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The sample `time` falls on, to [`Mixer::seek`] to, its
    /// [`Timeline::lead_in`] counted in; 0 for a time before the first.
    pub fn sample_at(&self, time: Micros) -> u64 {
        (self.lead_in as i64)
            .saturating_add(sample_from(time, self.sample_rate))
            .max(0) as u64
    }

    /// The sample 0:00 falls on: how long before it the first part starts, so
    /// that its notes are heard on time. It may grow as parts are added; a
    /// timeline [`Timeline::sharing`] with another has at least that one's.
    pub fn lead_in(&self) -> u64 {
        self.lead_in
    }

    /// Samples from the first to the end of the part that ends last, and in a room
    /// ([`Timeline::room`]) to where it has rung out.
    pub fn samples(&self) -> u64 {
        match self.parts.iter().map(Placed::end).max().unwrap_or(0) {
            0 => 0,
            end => {
                end + self
                    .room
                    .as_ref()
                    .map_or(0, |room| room.tail.samples as u64)
            }
        }
    }

    /// Samples from the first to where the last note is let go, or to where
    /// finished audio ends if that is later: what follows in time, a repeat of
    /// the piece, say, has its 0:00 here, at this less [`Timeline::lead_in`]
    /// counted from this one's. Past it only releases sound, up to
    /// [`Timeline::samples`].
    pub fn held(&self) -> u64 {
        self.parts.iter().map(Placed::held).max().unwrap_or(0)
    }

    /// A mixer at its start, of the parts it has now: parts added later are
    /// not heard in it, but sounds rendered later are. Mixers share the
    /// samples and may be read on any threads at once.
    pub fn mixer(&self) -> Mixer {
        Mixer::new(self)
    }

    /// The largest absolute sample a [`Timeline::mixer`] gives from 0 to the
    /// end, 0 without samples: after the peak limit, or for an
    /// [`Timeline::unlimited`] timeline of the plain sum, which may be above
    /// 1. It mixes the whole piece, block by block, and keeps none of it.
    ///
    /// Where a sound is not rendered yet it stops as the mixer does, so
    /// that it tells of the piece only once all is ([`Timeline::ready`]).
    pub fn peak(&self) -> f32 {
        self.highest()
    }
}
