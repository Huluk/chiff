//! Where a part is heard between the left and the right: louder on its side,
//! and later on the other, as a pair of microphones as far apart as the ears
//! takes it up.

use crate::error::Error;
use crate::signal::from_db;
use crate::time::{Micros, samples_for};
use crate::timeline::Stereo;

/// The most two sides may differ, in dB.
const MAX_LEVEL_DB: f64 = 48.0;

/// The latest a side may be.
const MAX_DELAY: Micros = Micros(10_000);

impl Stereo {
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
