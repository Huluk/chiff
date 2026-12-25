//! The session: what every track planned under it shares.

use crate::error::Error;
use crate::plan::track::{Pitch, Track};
use crate::plan::tuning::{Tuning, TuningTable, check_a4, key_hz};
use crate::plan::{Plan, rules};
use crate::renderer::{Data, Renderer};

/// What every track planned under it shares: the sample rate, A4 and the
/// tuning, and the measured data.
///
/// Planning renders nothing: each [`Plan`] lists the clips it needs, which
/// the caller renders ([`Renderer::render_clip`]) or fetches by id, and
/// where each sounds, which the caller mixes (see [`Plan`]) or a
/// [`crate::Timeline`] does.
///
/// A clip is rendered as long as its plan's longest use of it needs;
/// placements cut each note where it ends and fade it by the
/// instrument's release. Two clips of one id are equal, bit for bit, up
/// to where the shorter fades out (its last 80 ms; the plain tone's last
/// 20 ms), so a caller may serve a shorter clip from a longer render of
/// the same id, and keep one render per id at the length it chooses.
/// Every clip is rendered for at least 580 ms, from where that holds on
/// every instrument but the plain tone and the clarinet, which are
/// measured as loud as their own length makes them and rendered for it;
/// in a harmony every note's clip is rendered as Tontreffer renders it,
/// 1.5 or 1.6 s, a longer one in whole seconds (`doc/planner.md`). A
/// tongued start of a wind note, in a melody as in a harmony, is
/// shorter: rendered as far as it is played, its tongued start and
/// crossfade.
///
/// # Example
///
/// A harp track of three notes, planned, rendered and mixed
/// (`doc/planner.md`, "How to use"):
///
/// ```
/// use std::collections::HashMap;
///
/// use chiff::{Event, Harp, Instrument, Micros, Pitch, Session, Style, Track, TrackNote};
///
/// let session = Session::new(48_000)?;
/// let note = |key, start_ms| {
///     let (start, length) = (Micros::from_millis(start_ms), Micros::from_millis(400));
///     Event::Note(TrackNote::new(Pitch::Key(key), start, length))
/// };
/// // C4, D4, C4: one performer, three notes.
/// let track = Track::new(
///     Instrument::Harp(Harp::default()),
///     Style::Strums,
///     vec![note(60, 0), note(62, 500), note(60, 1000)],
/// );
///
/// // Four clips, C4 and D4 held and the release of each; C4 is placed twice
/// // (by default, `Variation::Same`; the harp has no seed anyway).
/// let plan = session.plan(&track)?;
/// assert_eq!(plan.clips().len(), 4);
/// let placed: Vec<_> = plan
///     .placements()
///     .iter()
///     .map(|p| (p.clip, p.at, p.count, p.release))
///     .collect();
/// // Each note as long as it is held, then its release of 300 ms, the next
/// // stroke ending it.
/// assert_eq!(
///     placed,
///     [
///         (0, 0, 19_200, false),
///         (1, 19_200, 4_800, true),
///         (2, 24_000, 19_200, false),
///         (3, 43_200, 4_800, true),
///         (0, 48_000, 19_200, false),
///         (1, 67_200, 14_400, true),
///     ]
/// );
/// // The last note is let go after 1.4 s; its release sounds on.
/// assert_eq!((plan.held(), plan.samples()), (67_200, 81_600));
///
/// // Each distinct id rendered once (a caller may keep renders by id).
/// let mut renderer = session.renderer();
/// let mut by_id = HashMap::new();
/// for clip in plan.clips() {
///     if !by_id.contains_key(clip.id()) {
///         by_id.insert(clip.id().clone(), renderer.render_clip(clip)?.samples);
///     }
/// }
///
/// // The placements mixed by the formula of `Plan`: 1.7 s of samples.
/// let rise = |x: f64| 0.5 - 0.5 * (std::f64::consts::PI * x).cos();
/// let mut out = vec![0.0f32; plan.samples() as usize];
/// for p in plan.placements() {
///     let clip = &by_id[plan.clips()[p.clip].id()];
///     let s = p.skip.resolve(clip);
///     let n = p.count.min(clip.len().saturating_sub(s));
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
///         let add = f64::from(clip[s + j]) * p.gain * level * fading;
///         out[i] = (f64::from(out[i]) + add) as f32;
///     }
/// }
/// // No `Track::fade_out_at`: the track's own fade is not applied.
/// assert!(plan.fade_out().is_none());
/// assert_eq!(out.len(), 81_600);
/// assert!(out.iter().any(|&x| x != 0.0));
/// # Ok::<(), chiff::Error>(())
/// ```
///
/// A flute melody of three notes, D5 and C5 twice, one after another: the
/// first with the flute's own attack, the two that follow tongued, each
/// the start alone of a note, so that the repeated C5 is one clip placed
/// twice; mixed as above:
///
/// ```
/// use chiff::{Event, Flute, Instrument, Micros, Pitch, Session, Style, Track, TrackNote};
///
/// let session = Session::new(48_000)?;
/// let note = |key, start_ms| {
///     let (start, length) = (Micros::from_millis(start_ms), Micros::from_millis(400));
///     Event::Note(TrackNote::new(Pitch::Key(key), start, length))
/// };
/// let track = Track::new(
///     Instrument::Flute(Flute::default()),
///     Style::Melody,
///     vec![note(74, 0), note(72, 400), note(72, 800)],
/// );
/// let plan = session.plan(&track)?;
///
/// // D5 of its own attack, 580 ms and the flute's breath of 70 ms after;
/// // the start alone of C5, tongued at 0.45 of the flute's attack, 550 ms.
/// let [d5, c5] = plan.clips() else { panic!("two clips") };
/// assert!(!d5.id().as_str().contains("-start"));
/// assert!(c5.id().as_str().contains("-t3fdccccccccccccd-start"));
/// assert_eq!((d5.samples(), c5.samples()), (31_200, 26_400));
/// let placed: Vec<_> = plan.placements().iter().map(|p| (p.clip, p.at)).collect();
/// assert_eq!(placed, [(0, 0), (1, 19_200), (1, 38_400)]);
/// // The last sounds on for its release of 80 ms, faded out over it.
/// let ends: Vec<_> = plan.placements().iter().map(|p| (p.count, p.fade_out)).collect();
/// assert_eq!(ends, [(19_200, 2_400), (19_200, 2_400), (23_040, 3_840)]);
/// let mut renderer = session.renderer();
/// for clip in plan.clips() {
///     assert_eq!(renderer.render_clip(clip)?.samples.len(), clip.samples());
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

    /// The tuning for tracks planned from now on; plans made before keep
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

    /// The tracks of one piece, checked and planned together on one time
    /// axis: one plan per track, in their order. The session is checked
    /// first (its A4, its tuning); then each track in turn, its error
    /// given as [`Error::InTrack`].
    pub fn plan_all(&self, tracks: &[Track]) -> Result<Vec<Plan>, Error> {
        self.check()?;
        tracks
            .iter()
            .enumerate()
            .map(|(i, track)| {
                rules::plan(self, track).map_err(|error| Error::InTrack {
                    track: i,
                    error: Box::new(error),
                })
            })
            .collect()
    }

    /// One track alone, as [`Session::plan_all`] plans it, its error as it
    /// is. Under a later tuning that hears other tracks it tunes the track
    /// as if alone.
    pub fn plan(&self, track: &Track) -> Result<Plan, Error> {
        self.check()?;
        rules::plan(self, track)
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
