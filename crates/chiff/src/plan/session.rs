//! The session: what every part planned under it shares.

use crate::error::Error;
use crate::plan::part::{Part, Pitch};
use crate::plan::tuning::{Tuning, TuningTable, check_a4, key_hz};
use crate::plan::{Plan, rules};
use crate::renderer::{Data, Renderer};

/// What every part planned under it shares: the sample rate, A4 and the
/// tuning, and the measured data.
///
/// Planning renders nothing: each [`Plan`] lists the layers it needs, which
/// the caller renders ([`Renderer::render_layer`]) or fetches by key, and
/// where each sounds, which the caller mixes (see [`Plan`]).
///
/// A layer is rendered as long as its plan's longest use of it needs;
/// placements cut each note where it ends and fade it by the
/// instrument's release. Two layers of one key are equal, bit for bit, up
/// to where the shorter fades out (its last 80 ms; the plain tone's last
/// 20 ms), so a caller may serve a shorter layer from a longer render of
/// the same key, and keep one render per key at the length it chooses.
/// Every layer is rendered for at least 580 ms, from where that holds on
/// every instrument but the plain tone and the clarinet, which are
/// measured as loud as their own length makes them and rendered for it
/// (`doc/planner.md`).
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

    /// A4 at `hz`, 220 to 880 Hz, checked when planned.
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

    /// The tuning for parts planned from now on; plans made before keep
    /// theirs.
    pub fn retune(&mut self, tuning: Tuning) {
        self.tuning = tuning;
    }

    /// 8 000 to 192 000 Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// A4 in Hz, as given: checked when planned ([`Error::InvalidA4`]).
    pub fn a4_hz(&self) -> f64 {
        self.a4_hz
    }

    /// How keys get their Hz now; equal temperament by default.
    pub fn current_tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The parts of one piece, checked and planned together on one time
    /// axis: one plan per part, in their order. The session is checked
    /// first (its A4, its tuning); then each part in turn, its error
    /// given as [`Error::InPart`].
    pub fn plan_all(&self, parts: &[Part]) -> Result<Vec<Plan>, Error> {
        self.check()?;
        parts
            .iter()
            .enumerate()
            .map(|(i, part)| {
                rules::plan(self, part).map_err(|error| Error::InPart {
                    part: i,
                    error: Box::new(error),
                })
            })
            .collect()
    }

    /// One part alone, as [`Session::plan_all`] plans it, its error as it
    /// is. Under a later tuning that hears other parts it tunes the part
    /// as if alone.
    pub fn plan(&self, part: &Part) -> Result<Plan, Error> {
        self.check()?;
        rules::plan(self, part)
    }

    /// A renderer at this session's rate with its data.
    pub fn renderer(&self) -> Renderer {
        Renderer::new(self.sample_rate)
            .expect("a session's rate is checked when it is made")
            .with_data(self.data.clone())
    }

    fn check(&self) -> Result<(), Error> {
        check_a4(self.a4_hz)?;
        match &self.tuning {
            Tuning::Table(table) => table.check(),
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
