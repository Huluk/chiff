//! The session: what every track planned under it shares.

use crate::error::Error;
use crate::instrument::{Instrument, Piano};
use crate::plan::track::{Pitch, Track};
use crate::plan::tuning::{Tuning, TuningTable, check_a4, key_hz};
use crate::plan::{Plan, rules};
use crate::renderer::{Data, Renderer, Samples};
use crate::timeline::{Part, Timeline};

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
    /// Whether notes are planned as though heard as they begin.
    #[cfg(any(test, feature = "testing"))]
    at_once: bool,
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
            #[cfg(any(test, feature = "testing"))]
            at_once: false,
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

    /// Plans notes, but a voice's and a cello's melodies, as though they were
    /// heard as they begin, for tests of the rules that join them.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn __heard_at_once(self) -> Session {
        Session {
            at_once: true,
            ..self
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn heard_at_once(&self) -> bool {
        self.at_once
    }

    #[cfg(not(any(test, feature = "testing")))]
    pub(crate) fn heard_at_once(&self) -> bool {
        false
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
        let swell_box = self.data.organ.map(|stops| stops.swell);
        Ok(rules::plan(self, track)?.in_box(swell_box))
    }

    /// A renderer at this session's rate with its data.
    pub fn renderer(&self) -> Renderer {
        Renderer::new(self.sample_rate)
            .expect("a session's rate is checked when it is made")
            .with_data(self.data.clone())
    }

    /// `track` alone, all of it at once: what a [`Timeline`] with nothing but it
    /// gives, its peaks held at 0.89 too. 0:00 of the track falls on sample
    /// [`Samples::lead_in`], and [`Samples::held`] is where its last note is let
    /// go. For a phrase to keep or to write to a file; a piece that plays while
    /// it is rendered, or has several tracks, needs the timeline.
    ///
    /// ```
    /// use chiff::{Clarinet, Event, Instrument, Micros, Pitch, Session, Style, Track, TrackNote};
    ///
    /// // Two quick notes, slurred into a longer one.
    /// let notes = [(69, 0, 100), (71, 100, 100), (72, 200, 600)];
    /// let events = notes.map(|(key, start, length)| {
    ///     let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
    ///     Event::Note(TrackNote::new(Pitch::Key(key), start, length))
    /// });
    /// let clarinet = Instrument::Clarinet(Clarinet::default());
    /// let track = Track::new(clarinet, Style::Melody, events.into());
    ///
    /// let sound = Session::new(48_000)?.render(&track)?;
    /// assert_eq!(sound.held, sound.lead_in + 38_400); // 800 ms
    /// # Ok::<(), chiff::Error>(())
    /// ```
    pub fn render(&self, track: &Track) -> Result<Samples, Error> {
        let mut timeline = Timeline::new(self.sample_rate)?;
        timeline.add(Part::track(self, track)?)?;
        while timeline.render_next(0)? {}
        let mut samples = vec![0.0; timeline.samples() as usize];
        timeline.mixer().fill(&mut samples);
        Ok(Samples {
            sample_rate: self.sample_rate,
            held: timeline.held() as usize,
            lead_in: timeline.lead_in() as usize,
            samples,
        })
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
