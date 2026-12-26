//! How far apart the two sides of stereo are.

use crate::time::Micros;

/// How a [`crate::Timeline`] sounds in stereo
/// ([`crate::Timeline::stereo`]): what sets the two sides apart for a part
/// panned wholly to one ([`crate::Part::pan`]). For a part between, both are
/// less in proportion, and in the middle nothing.
///
/// The defaults are what two cardioid microphones 17 cm apart, 110° between
/// them (ORTF), take up from a source at the edge of what they cover, 48°
/// off the middle: 8 dB and 0.4 ms.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stereo {
    /// How much quieter the far side is, 0 to 48 dB.
    pub level_db: f64,
    /// How much later the far side is, 0 to 10 ms, to the whole sample. Where
    /// the two sides may be added into one again, by a speaker say, 0 keeps
    /// the sound's colour: added to itself later, some frequencies of a sound
    /// grow weaker, at 0.4 ms those around 1.25 kHz first.
    pub delay: Micros,
}

impl Default for Stereo {
    fn default() -> Stereo {
        Stereo {
            level_db: 8.0,
            delay: Micros(400),
        }
    }
}

impl Stereo {
    /// With the far side quieter by `level_db`.
    pub fn level_db(self, level_db: f64) -> Stereo {
        Stereo { level_db, ..self }
    }

    /// With the far side later by `delay`.
    pub fn delay(self, delay: Micros) -> Stereo {
        Stereo { delay, ..self }
    }
}
