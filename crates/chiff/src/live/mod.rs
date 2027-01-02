//! An instrument played live: keys struck and let go as they come, their
//! lengths unknown ([`Live`], [`LivePlayer`]).

mod event;
mod player;
mod slurs;

// What does the work, private to this module.
mod limiter;
mod sounds;
#[cfg(test)]
mod tests;
mod voice;

pub use event::{LiveEvent, LiveNote};
pub use player::LivePlayer;

use std::sync::Arc;

use crate::error::Error;
use crate::instrument::Instrument;
use crate::plan::Session;
use sounds::Sounds;

const _: () = {
    const fn send<T: Send>() {}
    const fn sync<T: Sync>() {}
    send::<Live>();
    sync::<Live>();
    send::<LivePlayer>();
};

/// An instrument to be played live, from a keyboard say: a note sounds as
/// its key goes down and is let go when the key comes up.
///
/// It comes in two halves. The [`LivePlayer`] belongs to the audio callback:
/// it takes the keys and gives the samples. `Live` renders what the player
/// needs next, off the audio thread: call [`Live::render_next`] in a loop on
/// a thread of your own, or on several, for as long as you play. chiff starts
/// none itself.
///
/// The first 0.4 s of every key are rendered ahead ([`Live::ready`]), so that
/// a key sounds at once: the player adds 1 to 2 ms to the audio device's own
/// delay. The rest of a note is rendered while it sounds. When its key comes up,
/// the release follows as soon as it is rendered, usually within 10 ms and a
/// block. A note is the one [`crate::Sound::Note`] gives, sample for sample,
/// and so is its release; only the harp's silence before its strings speak is left out.
///
/// On the flute and the clarinet a key struck while another is held is slurred to
/// ([`LiveEvent::Slurs`]); on the guitar it is hammered on or pulled off while you ask
/// for that.
///
/// For the instruments with [`crate::Capability::Live`]: all but the cello
/// and the voice, whose notes start otherwise when they are held longer, and
/// the percussion.
///
/// ```
/// use chiff::{Instrument, Live, LiveEvent, LiveNote, Piano, Session};
///
/// let session = Session::new(48_000)?;
/// let piano = Instrument::Piano(Piano::default());
/// let (live, mut player) = Live::new(&session, &piano)?;
///
/// // On a thread of yours, until you stop playing; when it gives false,
/// // sleep for a millisecond and ask again.
/// while !live.ready() {
///     live.render_next()?;
/// }
///
/// // In the audio callback.
/// let mut block = [0.0; 256];
/// player.play(LiveEvent::On(LiveNote::new(60).gain_db(-3.0)));
/// player.fill(&mut block);
/// assert!(block.iter().any(|sample| *sample != 0.0));
/// player.play(LiveEvent::Off(60));
/// # Ok::<(), chiff::Error>(())
/// ```
#[derive(Debug)]
pub struct Live {
    sounds: Arc<Sounds>,
}

impl Live {
    /// `instrument` at the rate, the A4 and the tuning of `session`, and the
    /// player that goes with it. Nothing is rendered yet.
    ///
    /// Refused as [`crate::Part::track`] refuses them: a session, or options
    /// of the instrument, that break a rule, and with
    /// [`Error::Unsupported`] an instrument without
    /// [`crate::Capability::Live`]. A key that the tuning leaves out, or that
    /// is too high for the instrument, stays silent.
    pub fn new(session: &Session, instrument: &Instrument) -> Result<(Live, LivePlayer), Error> {
        let (sounds, inbox) = Sounds::new(session, instrument)?;
        let sounds = Arc::new(sounds);
        let player = LivePlayer::new(sounds.clone(), inbox);
        Ok((Live { sounds }, player))
    }

    /// Renders one sound: what is needed soonest by the notes that sound, or
    /// else the start of a key, those in the middle of the keyboard and played at
    /// an emphasis of 0 first. Gives false where there is nothing to do just now.
    ///
    /// Call it off the audio thread: a sound takes some milliseconds. On
    /// several threads at once the starts are there sooner and large chords
    /// are let go more promptly.
    pub fn render_next(&self) -> Result<bool, Error> {
        self.sounds.render_next()
    }

    /// Whether the start of every key is rendered, at an emphasis of 0. A key played
    /// before its start is there sounds as soon as it is. The other emphases of the
    /// piano, the guitar, the harp, the flute and the clarinet follow, as [`Live::render_next`] goes on; until one is
    /// there, a key sounds at the nearest that is. The 88 keys of a piano take
    /// about 60 MB in all.
    pub fn ready(&self) -> bool {
        self.sounds.ready()
    }
}
