//! The room a timeline sounds in: what comes back from its walls, added to
//! its sum before the peak limit. How it is made and mixed is in
//! doc/dev/room.md.

mod fft;
mod recorded;
mod reverb;
mod tail;

use std::sync::Arc;

use crate::error::Error;
use crate::signal::from_db;
use crate::timeline::Timeline;
use recorded::Recorded;
pub(super) use reverb::{Reverb, Wanted};
pub(super) use tail::Tail;
#[cfg(test)]
pub(super) use tail::sides;

/// The quietest and the loudest a room may be, in dB.
const LEVELS_DB: core::ops::RangeInclusive<f64> = -60.0..=12.0;

/// Which room a [`Room`] is.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoomKind {
    /// A small room without furniture: rings for about 1.2 s.
    Small,
    /// A concert hall: rings for about 1.8 s.
    Hall,
    /// A wooden church: rings for about 2.4 s.
    Church,
}

/// A room for a [`crate::Timeline`] to sound in ([`crate::Timeline::room`]).
///
/// ```
/// use chiff::{Part, Room, RoomKind, Timeline};
///
/// let church = Room::new(RoomKind::Church).level_db(-6.0);
/// let mut timeline = Timeline::new(48_000)?.room(church)?;
/// timeline.add(Part::audio([0.5; 480], 48_000)?)?;
/// // It rings on after the last part.
/// assert!(timeline.samples() > 2 * 48_000);
/// # Ok::<(), chiff::Error>(())
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// Which one.
    pub kind: RoomKind,
    /// How loud the room is against the sound itself, −60 to 12 dB; 0 as heard from
    /// a seat in it. Lower sounds nearer.
    pub level_db: f64,
}

impl Room {
    /// The room of `kind`, as heard from a seat in it.
    pub fn new(kind: RoomKind) -> Room {
        Room {
            kind,
            level_db: 0.0,
        }
    }

    /// Louder or quieter against the sound itself by `level_db`.
    pub fn level_db(self, level_db: f64) -> Room {
        Room { level_db, ..self }
    }

    fn check(&self) -> Result<(), Error> {
        let Room { level_db, .. } = *self;
        if LEVELS_DB.contains(&level_db) {
            Ok(())
        } else {
            Err(Error::InvalidRoom { level_db })
        }
    }
}

impl RoomKind {
    pub(super) fn recorded(self) -> &'static Recorded {
        match self {
            RoomKind::Small => &recorded::SMALL,
            RoomKind::Hall => &recorded::HALL,
            RoomKind::Church => &recorded::CHURCH,
        }
    }
}

/// For the recipe `tuning/rooms/`.
#[cfg(feature = "tuning")]
pub(crate) mod tuning {
    use super::RoomKind;
    use super::tail::sides;

    /// How long `kind` takes to fall by 60 dB, in s, and how much comes back, in
    /// dB, by octave from 125 Hz.
    pub fn recorded(kind: RoomKind) -> ([f64; 7], [f64; 7]) {
        let recorded = kind.recorded();
        (recorded.decay, recorded.late_db)
    }

    /// What comes back of a click of 1 in `kind`, on the left and on the right.
    pub fn after_a_click(kind: RoomKind, sample_rate: u32) -> (Vec<f64>, Vec<f64>) {
        sides(kind.recorded(), sample_rate)
    }
}

/// A [`Room`] made ready for a timeline.
#[derive(Debug, Clone)]
pub(super) struct Ringing {
    kind: RoomKind,
    pub(super) tail: Arc<Tail>,
    /// The gains of the sound itself and of the room.
    pub(super) dry: f64,
    pub(super) wet: f64,
}

impl Ringing {
    fn new(room: Room, tail: Arc<Tail>) -> Ringing {
        // A held note stays about as loud as it is without the room.
        let wet = from_db(room.level_db);
        let dry = 1.0 / (1.0 + wet * wet * room.kind.recorded().power()).sqrt();
        Ringing {
            kind: room.kind,
            tail,
            dry,
            wet: wet * dry,
        }
    }
}

impl Timeline {
    /// [`Timeline::room`].
    pub(super) fn ring(&mut self, room: Option<Room>) -> Result<(), Error> {
        let Some(room) = room else {
            self.room = None;
            return Ok(());
        };
        room.check()?;
        let tail = match &self.room {
            Some(now) if now.kind == room.kind => now.tail.clone(),
            _ => Arc::new(Tail::new(room.kind.recorded(), self.sample_rate)),
        };
        self.room = Some(Ringing::new(room, tail));
        Ok(())
    }
}
