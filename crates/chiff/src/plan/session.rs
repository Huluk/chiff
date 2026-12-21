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
/// the caller renders ([`Renderer::render_layer`]) or fetches by id, and
/// where each sounds, which the caller mixes (see [`Plan`]).
///
/// A layer is rendered as long as its plan's longest use of it needs;
/// placements cut each note where it ends and fade it by the
/// instrument's release. Two layers of one id are equal, bit for bit, up
/// to where the shorter fades out (its last 80 ms; the plain tone's last
/// 20 ms), so a caller may serve a shorter layer from a longer render of
/// the same id, and keep one render per id at the length it chooses.
/// Every layer is rendered for at least 580 ms, from where that holds on
/// every instrument but the plain tone and the clarinet, which are
/// measured as loud as their own length makes them and rendered for it
/// (`doc/planner.md`).
///
/// # Example
///
/// A harp part of three notes, planned, rendered and mixed
/// (`doc/planner.md`, "How to use"):
///
/// ```
/// use std::collections::HashMap;
///
/// use chiff::{Event, Harp, Instrument, Micros, Part, PartNote, Pitch, Session, Texture};
///
/// let session = Session::new(48_000)?;
/// let note = |key, start_ms| {
///     let (start, length) = (Micros::from_millis(start_ms), Micros::from_millis(400));
///     Event::Note(PartNote::new(Pitch::Key(key), start, length))
/// };
/// // C4, D4, C4: one performer, three notes.
/// let part = Part::new(
///     Instrument::Harp(Harp::default()),
///     Texture::Strums,
///     vec![note(60, 0), note(62, 500), note(60, 1000)],
/// );
///
/// // Two layers (C4, D4), each 580 ms; three placements, C4 placed twice
/// // (by default, `Variation::Same`; the harp has no seed anyway).
/// let plan = session.plan(&part)?;
/// assert_eq!(plan.layers().len(), 2);
/// assert!(plan.layers().iter().all(|layer| layer.samples() == 27_840));
/// let placed: Vec<_> = plan.placements().iter().map(|p| (p.layer, p.at)).collect();
/// assert_eq!(placed, [(0, 0), (1, 24_000), (0, 48_000)]);
/// for p in plan.placements() {
///     assert_eq!((p.count, p.fade_out, p.gain), (19_200, 1_920, 1.0));
/// }
///
/// // Each distinct id rendered once (a caller may keep renders by id).
/// let mut renderer = session.renderer();
/// let mut by_id = HashMap::new();
/// for layer in plan.layers() {
///     if !by_id.contains_key(layer.id()) {
///         by_id.insert(layer.id().clone(), renderer.render_layer(layer)?.samples);
///     }
/// }
///
/// // The placements mixed by the formula of `Plan`: 1.4 s of samples.
/// let rise = |x: f64| 0.5 - 0.5 * (std::f64::consts::PI * x).cos();
/// let mut out = vec![0.0f32; plan.samples() as usize];
/// for p in plan.placements() {
///     let layer = &by_id[plan.layers()[p.layer].id()];
///     let s = p.skip.resolve(layer);
///     let n = p.count.min(layer.len().saturating_sub(s));
///     for j in 0..n {
///         let left = n - 1 - j;
///         let fading = if left < p.fade_out {
///             rise(left as f64 / p.fade_out as f64)
///         } else {
///             1.0
///         };
///         let mut level = p.level;
///         for g in &p.glides {
///             let j = j as i64;
///             if j < g.at {
///                 break;
///             }
///             level = if j >= g.at + g.over as i64 {
///                 g.to
///             } else {
///                 level + (g.to - level) * rise((j - g.at) as f64 / g.over as f64)
///             };
///         }
///         let i = p.at as usize + j;
///         let add = f64::from(layer[s + j]) * p.gain * level * fading;
///         out[i] = (f64::from(out[i]) + add) as f32;
///     }
/// }
/// // No `Part::fade_out_at`: the part's own fade is not applied.
/// assert!(plan.fade_out().is_none());
/// assert_eq!(out.len(), 67_200);
/// assert!(out.iter().any(|&x| x != 0.0));
/// # Ok::<(), chiff::Error>(())
/// ```
///
/// A flute line of three notes, D5 and C5 twice, one after another: the
/// first with the flute's own attack, the two that follow tongued, each
/// the start alone of a note, so that the repeated C5 is one layer placed
/// twice; mixed as above:
///
/// ```
/// use chiff::{Event, Flute, Instrument, Micros, Part, PartNote, Pitch, Session, Texture};
///
/// let session = Session::new(48_000)?;
/// let note = |key, start_ms| {
///     let (start, length) = (Micros::from_millis(start_ms), Micros::from_millis(500));
///     Event::Note(PartNote::new(Pitch::Key(key), start, length))
/// };
/// let part = Part::new(
///     Instrument::Flute(Flute::default()),
///     Texture::Line,
///     vec![note(74, 0), note(72, 500), note(72, 1000)],
/// );
/// let plan = session.plan(&part)?;
///
/// // D5 of its own attack, 580 ms and the flute's breath of 70 ms after;
/// // the start alone of C5, tongued at 0.45 of the flute's attack, 550 ms.
/// let [d5, c5] = plan.layers() else { panic!("two layers") };
/// assert!(!d5.id().as_str().contains("-start"));
/// assert!(c5.id().as_str().contains("-t3fdccccccccccccd-start"));
/// assert_eq!((d5.samples(), c5.samples()), (31_200, 26_400));
/// let placed: Vec<_> = plan.placements().iter().map(|p| (p.layer, p.at)).collect();
/// assert_eq!(placed, [(0, 0), (1, 24_000), (1, 48_000)]);
/// for p in plan.placements() {
///     assert_eq!((p.count, p.fade_out, p.gain), (24_000, 2_400, 1.0));
/// }
/// let mut renderer = session.renderer();
/// for layer in plan.layers() {
///     assert_eq!(renderer.render_layer(layer)?.samples.len(), layer.samples());
/// }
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
