//! The palm of the plucking hand resting on the strings beside the bridge.

use core::fmt;

use super::kinds::{Response, along, db_at};

/// How firmly the palm of the plucking hand rests on the strings beside the
/// bridge, from 0 to 100 %. The firmer, the shorter and duller they sound;
/// lifted, the default, it changes nothing.
///
/// ```
/// use chiff::{Guitar, Instrument, Micros, Note, PalmMute};
///
/// let guitar = Instrument::Guitar(Guitar::default());
/// let open = Note::new(guitar, 82.41, Micros::from_millis(300));
/// assert_eq!(open.palm_mute, PalmMute::OFF);
/// let muted = open.palm_mute(PalmMute::percent(50));
/// assert_eq!(muted.palm_mute.firmness(), 50);
/// ```
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PalmMute {
    firmness: u8,
}

impl PalmMute {
    /// The palm lifted, the default.
    pub const OFF: PalmMute = PalmMute::percent(0);
    /// As guitarists usually mute.
    pub const USUAL: PalmMute = PalmMute::percent(50);
    /// As firmly as the firmest of them: hardly more than a thud.
    pub const FIRM: PalmMute = PalmMute::percent(100);

    /// `firmness` per cent, 0 to 100; more counts as 100.
    pub const fn percent(firmness: u8) -> PalmMute {
        PalmMute {
            firmness: if firmness > 100 { 100 } else { firmness },
        }
    }

    /// How firmly it rests on the strings, 0 to 100.
    pub const fn firmness(self) -> u8 {
        self.firmness
    }

    /// What it does to a partial at `hz`: how much faster that falls, per s,
    /// and how much softer it starts, in dB.
    pub(super) fn on(self, hz: f64) -> (f64, f64) {
        let half = f64::from(self.firmness) / 50.0;
        let loss = along(USUAL.loss, hz);
        let tone = db_at(USUAL.tone, hz);
        if half <= 1.0 {
            return (half * loss, half * tone);
        }
        let firmer = half - 1.0;
        (
            loss * (along(FIRM.loss, hz) / loss).powf(firmer),
            tone + firmer * (db_at(FIRM.tone, hz) - tone),
        )
    }
}

impl fmt::Debug for PalmMute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PalmMute({} %)", self.firmness)
    }
}

/// A palm on the strings: how much faster a partial falls, per s, and how it
/// changes the partial's start, in dB, both over Hz.
pub(super) struct Palm {
    pub(super) loss: &'static Response,
    pub(super) tone: &'static Response,
}

/// The middle and the two firmest of seven steel-string guitars (AG-PT-set);
/// see `tuning/guitar-palm`.
pub(super) const USUAL: Palm = Palm {
    loss: &[
        (100.0, 2.4),
        (200.0, 4.3),
        (400.0, 11.0),
        (800.0, 34.0),
        (1600.0, 58.1),
        (3200.0, 65.4),
        (6400.0, 58.2),
    ],
    tone: &[
        (100.0, -1.6),
        (200.0, -0.5),
        (400.0, 0.0),
        (800.0, -1.3),
        (1600.0, -3.3),
        (3200.0, -9.4),
        (6400.0, -13.9),
    ],
};
pub(super) const FIRM: Palm = Palm {
    loss: &[
        (100.0, 3.0),
        (200.0, 14.4),
        (400.0, 52.3),
        (800.0, 74.6),
        (1600.0, 88.9),
        (3200.0, 96.7),
        (6400.0, 100.3),
    ],
    tone: &[
        (100.0, -1.8),
        (200.0, -0.3),
        (400.0, 0.0),
        (800.0, -7.9),
        (1600.0, -13.3),
        (3200.0, -14.7),
        (6400.0, -18.8),
    ],
};
