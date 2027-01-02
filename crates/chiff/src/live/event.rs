//! What a player does at the keys.

use crate::instrument::PianoPedal;

/// Something done at the instrument, for [`crate::LivePlayer::play`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LiveEvent {
    /// A key goes down. A note that still sounds on it gives way.
    On(LiveNote),
    /// The key, a MIDI note number, comes up.
    Off(u8),
    /// The sustaining pedal goes down or comes up. Notes let go while it is
    /// down sound on until it comes up. Heard on the piano alone, and from
    /// halfway on as all the way down.
    Pedal(PianoPedal),
    /// Whether a key struck while another is held, or up to 15 ms after it came
    /// up, is slurred to, one note sounding at a time: as the key comes up, the
    /// one struck last of those still held is slurred back to. So it is to begin
    /// with on the flute and the clarinet. Without, each key sounds by itself,
    /// several at once. A change lets all keys go.
    ///
    /// On the guitar it is off to begin with, like a pedal to hold down for
    /// hammer-ons and pull-offs: a key up to 4 semitones from one that is held
    /// sounds on that one's string, and the other strings ring on. Farther away,
    /// below the open string, or within 30 ms of the other key, it is plucked. A
    /// change leaves what sounds as it is. The other instruments do not slur live.
    Slurs(bool),
    /// The gain of all that sounds and will, in dB, 0 to begin with: a volume
    /// control. It glides there in 20 ms.
    Gain(f64),
    /// All keys come up; the pedal stays as it is.
    AllOff,
    /// All falls silent within 10 ms, whatever the pedal, which comes up.
    Silence,
}

/// A key struck.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveNote {
    /// A MIDI note number, 60 for C4, tuned by the session.
    pub key: u8,
    /// At most 48 dB, a higher gain counts as that; 0 is note loudness.
    pub gain_db: f64,
    /// How strongly it is played, from −1 to 1, as [`crate::Note::emphasis`],
    /// taken to the nearest quarter. Left out on instruments without it.
    /// [`crate::improvise::emphasis_for`] gives one that goes with a gain.
    pub emphasis: f64,
}

impl LiveNote {
    /// `key` at note loudness, neither strongly nor gently.
    pub fn new(key: u8) -> LiveNote {
        LiveNote {
            key,
            gain_db: 0.0,
            emphasis: 0.0,
        }
    }

    pub fn gain_db(self, gain_db: f64) -> LiveNote {
        LiveNote { gain_db, ..self }
    }

    pub fn emphasis(self, emphasis: f64) -> LiveNote {
        LiveNote { emphasis, ..self }
    }
}
