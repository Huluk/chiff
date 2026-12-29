//! The session: what every track planned under it shares.

use crate::error::Error;
use crate::instrument::{Instrument, Piano};
use crate::plan::track::{Pitch, Track};
use crate::plan::tuning::{Tuning, TuningTable, check_a4, key_hz};
use crate::plan::{Plan, rules};
use crate::renderer::{Data, HeardNote, Renderer};

/// What every track of a piece shares: the sample rate, A4 and the
/// tuning, and the measured data.
///
/// Give it to every [`crate::Part::track`] of a piece, at the rate of its
/// [`crate::Timeline`], whose example shows both. Planning a track renders
/// nothing: it checks it and finds the sounds it needs and where each one
/// sounds.
///
/// ```
/// use chiff::{Session, Tuning, TuningTable};
///
/// // Baroque pitch in quarter-comma meantone, most major thirds pure.
/// let meantone = [
///     10.3, -13.7, 3.4, 20.5, -3.4, 13.7, -10.3, 6.8, -17.1, 0.0, 17.1, -6.8,
/// ];
/// let session = Session::new(48_000)?
///     .a4(415.0)
///     .tuning(Tuning::Table(TuningTable::twelve(meantone)));
/// assert_eq!((session.sample_rate(), session.a4_hz()), (48_000, 415.0));
/// # Ok::<(), chiff::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    sample_rate: u32,
    a4_hz: f64,
    tuning: Tuning,
    data: Data,
}

impl Session {
    /// At `sample_rate` (8 000 to 192 000 Hz), A4 = 440 Hz, equal
    /// temperament.
    pub fn new(sample_rate: u32) -> Result<Session, Error> {
        Renderer::new(sample_rate)?;
        Ok(Session {
            sample_rate,
            a4_hz: 440.0,
            tuning: Tuning::Table(TuningTable::equal()),
            data: Data::default(),
        })
    }

    /// A4 at `hz`, 220 to 880 Hz, checked with each track.
    pub fn a4(self, hz: f64) -> Session {
        Session { a4_hz: hz, ..self }
    }

    /// Tuned by `tuning`.
    pub fn tuning(self, tuning: Tuning) -> Session {
        Session { tuning, ..self }
    }

    /// The measured data its renderers get ([`Session::renderer`]).
    pub fn with_data(self, data: Data) -> Session {
        Session { data, ..self }
    }

    /// 8 000 to 192 000 Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// A4 in Hz, as given: checked with each track ([`Error::InvalidA4`]).
    pub fn a4_hz(&self) -> f64 {
        self.a4_hz
    }

    /// `track` checked and planned, the session first (its A4, its tuning).
    pub(crate) fn plan(&self, track: &Track) -> Result<Plan, Error> {
        self.check()?;
        rules::plan(self, track)
    }

    /// When each note of `track` is heard, counted from the track's start, in
    /// the order of its events and, in a chord, of its pitches: what is played
    /// late, early, rolled or slurred counted in, as [`crate::Part::track`] plays it
    /// under this session. Computed, not rendered, as
    /// [`Renderer::attack_point`] is.
    ///
    /// A note that does not sound has none: one after the track's fade-out,
    /// or of no length. Refuses the tracks [`crate::Part::track`] refuses, and an
    /// organ's without its data ([`Session::with_data`]).
    pub fn attack_points(&self, track: &Track) -> Result<Vec<HeardNote>, Error> {
        self.check()?;
        rules::attack_points(self, track)
    }

    /// A renderer at this session's rate with its data.
    pub fn renderer(&self) -> Renderer {
        Renderer::new(self.sample_rate)
            .expect("a session's rate is checked when it is made")
            .with_data(self.data.clone())
    }

    pub(crate) fn data(&self) -> &Data {
        &self.data
    }

    pub(crate) fn check(&self) -> Result<(), Error> {
        check_a4(self.a4_hz)?;
        match &self.tuning {
            Tuning::Table(table) => table.check(),
        }
    }

    /// `instrument` with its strings tuned as this session tunes.
    pub(crate) fn strung(&self, instrument: Instrument) -> Instrument {
        let Tuning::Table(table) = &self.tuning;
        match instrument {
            Instrument::Piano(piano) => Instrument::Piano(Piano {
                strung: table.keys(self.a4_hz),
                ..piano
            }),
            other => other.strung_to(table.a4(self.a4_hz)),
        }
    }

    /// The Hz of `pitch` of the event at `at`.
    pub(crate) fn hz(&self, pitch: Pitch, at: usize) -> Result<f64, Error> {
        let at_event = |error| match error {
            Error::InvalidKey { key, .. } => Error::InvalidKey { key, at: Some(at) },
            error => error,
        };
        match pitch {
            Pitch::Key(key) => match &self.tuning {
                Tuning::Table(table) => table.hz(key, self.a4_hz).map_err(at_event),
            },
            Pitch::Exact { key, .. } if key > 127 => Err(Error::InvalidKey { key, at: Some(at) }),
            Pitch::Exact { key, cents } => Ok(key_hz(key, cents, self.a4_hz)),
        }
    }
}
