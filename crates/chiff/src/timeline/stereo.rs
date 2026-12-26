//! Where a part is heard between the left and the right: louder on its side,
//! and later on the other, as a pair of microphones as far apart as the ears
//! takes it up.

use crate::error::Error;
use crate::signal::from_db;
use crate::time::{Micros, samples_for};

/// The most two sides may differ, in dB.
const MAX_LEVEL_DB: f64 = 48.0;

/// The latest a side may be.
const MAX_DELAY: Micros = Micros(10_000);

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

    pub(super) fn check(&self) -> Result<(), Error> {
        let Stereo { level_db, delay } = *self;
        if (0.0..=MAX_LEVEL_DB).contains(&level_db) && (0..=MAX_DELAY.0).contains(&delay.0) {
            Ok(())
        } else {
            Err(Error::InvalidStereo { level_db, delay })
        }
    }

    /// The left and the right side of a part at `pan`: together as much power
    /// as the part, so that it is as loud wherever it is.
    pub(super) fn sides(&self, pan: f64, sample_rate: u32) -> [Side; 2] {
        let off = pan.abs();
        let quieter = from_db(-self.level_db * off);
        let gain = 1.0 / (1.0 + quieter * quieter).sqrt();
        let later = Micros((self.delay.0 as f64 * off).round() as i64);
        let near = Side { gain, delay: 0 };
        let far = Side {
            gain: gain * quieter,
            delay: samples_for(later, sample_rate) as u64,
        };
        if pan < 0.0 { [near, far] } else { [far, near] }
    }
}

/// One side of a part: its gain, over the part's own, and how many samples
/// later it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Side {
    pub(super) gain: f64,
    pub(super) delay: u64,
}

pub(super) fn check_pan(pan: f64, at: usize) -> Result<(), Error> {
    if (-1.0..=1.0).contains(&pan) {
        Ok(())
    } else {
        Err(Error::InvalidPan { pan, at })
    }
}
