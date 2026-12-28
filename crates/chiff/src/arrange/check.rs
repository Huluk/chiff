//! Whether a tune is as [`Tune`] says.

use crate::arrange::error::TuneError;
use crate::arrange::tune::Tune;

/// The longest tune, in quarter notes: hours of music.
const LONGEST: i64 = 100_000;

impl Tune {
    /// Whether strums may start at `from`.
    pub(crate) fn check_from(&self, from: i64) -> Result<(), TuneError> {
        let longest = LONGEST * self.quarter;
        if (-longest..=longest).contains(&from) {
            Ok(())
        } else {
            Err(TuneError::From { from })
        }
    }

    pub(crate) fn check(&self) -> Result<(), TuneError> {
        let quarter = self.quarter;
        if !(4..=1 << 20).contains(&quarter) || quarter % 4 != 0 {
            return Err(TuneError::Quarter { quarter });
        }
        let longest = LONGEST * quarter;
        let time = |tick: i64| (0..=longest).contains(&tick);
        let mut before = 0;
        for (at, note) in self.notes.iter().enumerate() {
            let follows = note.start >= before && time(note.start) && time(note.length);
            before = note.start.saturating_add(note.length);
            if !follows || !time(before) {
                return Err(TuneError::Note { at });
            }
        }
        if let Some(end) = self.end.filter(|&end| end < before || !time(end)) {
            return Err(TuneError::End { end });
        }
        if let Some(signature) = self.signature.filter(|s| !(-7..=7).contains(s)) {
            return Err(TuneError::Signature { signature });
        }
        if self.chant.is_some() {
            return Ok(());
        }
        let downbeat = self.downbeat;
        if !(-longest..=longest).contains(&downbeat) {
            return Err(TuneError::Downbeat { downbeat });
        }
        let mut before = 0;
        for (at, &(tick, _)) in self.metre_changes.iter().enumerate() {
            if tick < before || !time(tick) {
                return Err(TuneError::MetreChange { at });
            }
            before = tick;
        }
        let refused = |c: &(i64, i64)| !time(c.0) || !time(c.1);
        match self.caesuras.iter().position(refused) {
            Some(at) => Err(TuneError::Caesura { at }),
            None => Ok(()),
        }
    }
}
