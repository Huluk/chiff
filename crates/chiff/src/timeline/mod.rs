//! Level 2's last step: tracks and finished audio on one time axis
//! ([`Timeline`]), rendered while it plays and read block by block
//! ([`Mixer`]).

mod limiter;
mod mixer;
mod part;
mod slot;
mod stereo;
#[cfg(test)]
mod tests;

pub use mixer::Mixer;
pub use part::Part;
pub use stereo::Stereo;

use std::collections::HashMap;
use std::sync::Arc;

use limiter::REACH;
use part::{Planned, Source};
use slot::{Shared, Slot};
use stereo::{Side, check_pan};

use crate::error::Error;
use crate::plan::{ClipId, Estimate, check_gain};
use crate::renderer::Renderer;
use crate::signal::{from_db, peak_of};
use crate::synth::let_go::Levels;
use crate::synth::loudness::Meter;
use crate::time::{Micros, sample_at, samples_for};

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<Part>();
    send_sync::<Timeline>();
    send_sync::<Mixer>();
};

/// Samples [`Timeline::peak`] mixes at once.
const PEAK_BLOCK: usize = 4096;

/// A whole piece: its [`Part`]s on one time axis from 0, at one sample
/// rate, mono unless asked for in stereo ([`Timeline::stereo`]). It mixes nothing itself; a [`Mixer`] reads it, a block at
/// a time.
///
/// Tracks ([`Part::track`]) are rendered by [`Timeline::render_next`], a
/// sound at a time and the one needed soonest first, so that a piece can
/// start long before all of it is there: call it in a loop on threads of
/// your own, and start playing once [`Timeline::ready`] is far enough
/// ahead. A sound that several notes or tracks have in common is rendered
/// once.
///
/// Where its sum goes above 0.89 (−1 dBFS) it is held there, unless
/// [`Timeline::unlimited`]: the gain falls to what the loudest sample of
/// a millisecond needs over the 5 ms before and rises back over 200 ms.
/// Everything else is untouched.
///
/// # Example
///
/// A harp's C4 and E4 against an accented click, one second and the last
/// note's release of 0.3 s:
///
/// ```
/// use chiff::{
///     Event, Harp, Hit, Instrument, Metronome, Micros, Part, Pitch, Session, Sound, Strength,
///     Style, Timeline, Track, TrackNote,
/// };
///
/// let session = Session::new(48_000)?;
/// let half = Micros::from_millis(500);
/// let track = Track::new(
///     Instrument::Harp(Harp::default()),
///     Style::Strums,
///     vec![
///         Event::Note(TrackNote::new(Pitch::Key(60), Micros(0), half)),
///         Event::Note(TrackNote::new(Pitch::Key(64), half, half)),
///     ],
/// );
/// let harp = Part::track(&session, &track)?;
///
/// // Any finished audio is a part too.
/// let click = Hit::new(Instrument::Metronome(Metronome::default()));
/// let click = session.renderer().render(&Sound::Hit(click.strength(Strength::Accented)))?;
/// let click = Part::audio(click.samples, 48_000)?;
///
/// let mut timeline = Timeline::new(48_000)?;
/// timeline.add(harp)?;
/// timeline.add(click.at(half).gain_db(-3.0))?;
/// assert_eq!(timeline.samples(), 63_216);
/// assert_eq!(timeline.held(), 48_000);
/// while timeline.render_next(0)? {}
///
/// let mut mixer = timeline.mixer();
/// let mut block = [0.0; 512];
/// let mut out = Vec::new();
/// loop {
///     let count = mixer.fill(&mut block);
///     if count == 0 {
///         break;
///     }
///     out.extend_from_slice(&block[..count]);
/// }
/// assert_eq!(out.len(), 63_216);
/// # Ok::<(), chiff::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Timeline {
    sample_rate: u32,
    limited: bool,
    stereo: Option<Stereo>,
    parts: Vec<Placed>,
    /// The sounds to render, those of its parts and of a timeline it was
    /// made from ([`Timeline::sharing`]).
    sounds: HashMap<ClipId, Vec<Shared>>,
    levels: Arc<Levels>,
}

/// How loud a timeline is ([`Timeline::measure`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Of its loudest 400 ms, in LUFS (ITU-R BS.1770, ungated), negative
    /// infinity for silence. Every note of chiff's is at −16 by itself.
    pub loudest: f64,
    /// Its highest sample in dB, 0 at full scale.
    pub peak: f64,
}

/// A part where it sounds.
#[derive(Debug, Clone)]
struct Placed {
    source: Source,
    at: u64,
    gain: f64,
    pan: f64,
    /// The left and the right one, `gain` counted in, in stereo.
    sides: Option<[Side; 2]>,
}

impl Placed {
    /// Sets its sides for `stereo`, none for mono.
    fn place(&mut self, stereo: Option<Stereo>) {
        self.sides = stereo.map(|stereo| {
            let sides = stereo.sides(self.pan, self.source.sample_rate());
            sides.map(|side| Side {
                gain: side.gain * self.gain,
                ..side
            })
        });
    }

    /// How many samples after `at` its later side starts.
    fn delay(&self) -> u64 {
        self.sides
            .map_or(0, |[left, right]| left.delay.max(right.delay))
    }

    /// [`Planned::soonest`], in the timeline's samples.
    fn soonest(&self, from: u64, wanted: impl Fn(&Slot) -> bool) -> Option<(u64, &Slot)> {
        let Source::Plan(planned) = &self.source else {
            return None;
        };
        planned
            .soonest(from.saturating_sub(self.at + self.delay()), wanted)
            .map(|(at, slot)| (self.at + at, slot))
    }

    /// The sample after its last; 0 for one of no samples.
    fn end(&self) -> u64 {
        match self.source.samples() {
            0 => 0,
            samples => self.at + samples + self.delay(),
        }
    }

    /// Where its last note is let go; 0 for one of no samples.
    fn held(&self) -> u64 {
        match self.source.samples() {
            0 => 0,
            _ => self.at + self.source.held(),
        }
    }
}

impl Timeline {
    /// At `sample_rate` (8 000 to 192 000 Hz), without parts.
    pub fn new(sample_rate: u32) -> Result<Timeline, Error> {
        Renderer::new(sample_rate)?;
        Ok(Timeline {
            sample_rate,
            limited: true,
            stereo: None,
            parts: Vec::new(),
            sounds: HashMap::new(),
            levels: Arc::default(),
        })
    }

    /// Without parts, at the rate of `other`, limited or not and in stereo or not
    /// as it is;
    /// tracks added to it take the sounds they have in common with those of
    /// `other` from there, rendered or not. For what is built anew with
    /// little changed: a track muted or at another gain, another range of
    /// bars.
    pub fn sharing(other: &Timeline) -> Timeline {
        let mut sounds: HashMap<ClipId, Vec<Shared>> = HashMap::new();
        for sound in other.parts.iter().flat_map(|part| part.source.sounds()) {
            let known = sounds.entry(sound.0.id().clone()).or_default();
            if !known.iter().any(|known| known.is(sound)) {
                known.push(sound.clone());
            }
        }
        Timeline {
            sample_rate: other.sample_rate,
            limited: other.limited,
            stereo: other.stereo,
            parts: Vec::new(),
            sounds,
            levels: other.levels.clone(),
        }
    }

    /// The plain sum of its parts, which may go above full scale: for a
    /// caller that limits or measures it itself.
    pub fn unlimited(self) -> Timeline {
        Timeline {
            limited: false,
            ..self
        }
    }

    /// In stereo, its parts where their [`Part::pan`] puts them. A
    /// [`Mixer::fill`] then gives a left and a right sample in turns; lengths
    /// and places in the piece stay in samples of one side. A part is as loud
    /// as in mono, wherever it is, by [`Timeline::estimate`] and
    /// [`Timeline::measure`], which add the power of both sides: one in the
    /// middle is 3 dB lower on each side than its mono samples. One gain holds
    /// the peaks of both sides. Refused: [`Error::InvalidStereo`].
    ///
    /// ```
    /// use chiff::{Part, Stereo, Timeline};
    ///
    /// let mut timeline = Timeline::new(48_000)?.stereo(Stereo::default())?;
    /// timeline.add(Part::audio([0.5; 480], 48_000)?.pan(-0.5))?;
    /// let mut block = [0.0; 2 * 480];
    /// assert_eq!(timeline.mixer().fill(&mut block), 2 * 480);
    /// let (left, right) = (block[400], block[401]);
    /// assert!(left > right);
    /// # Ok::<(), chiff::Error>(())
    /// ```
    pub fn stereo(mut self, stereo: Stereo) -> Result<Timeline, Error> {
        stereo.check()?;
        self.stereo = Some(stereo);
        for part in &mut self.parts {
            part.place(self.stereo);
        }
        Ok(self)
    }

    /// Adds `part`; parts are summed in the order they were added. Refused,
    /// `at` the parts added before it: a part at another sample rate
    /// ([`Error::InvalidSampleRate`], the part's), one starting before 0
    /// ([`Error::InvalidStart`]), a gain not finite or above 48 dB
    /// ([`Error::InvalidGain`]), and a pan not in −1..=1
    /// ([`Error::InvalidPan`]).
    pub fn add(&mut self, part: Part) -> Result<(), Error> {
        let at = self.parts.len();
        let Part {
            mut source,
            start,
            gain_db,
            pan,
        } = part;
        if source.sample_rate() != self.sample_rate {
            return Err(Error::InvalidSampleRate(source.sample_rate()));
        }
        if start.0 < 0 {
            return Err(Error::InvalidStart { start, at });
        }
        check_gain(gain_db, Some(at))?;
        check_pan(pan, at)?;
        if let Source::Plan(planned) = &mut source {
            self.share(planned);
        }
        let mut placed = Placed {
            source,
            at: self.sample_at(start),
            gain: from_db(gain_db),
            pan,
            sides: None,
        };
        placed.place(self.stereo);
        self.parts.push(placed);
        Ok(())
    }

    /// Puts sounds it has in place of those of `planned` they serve for.
    fn share(&mut self, planned: &mut Arc<Planned>) {
        let mut sounds = planned.sounds.clone();
        for sound in &mut sounds {
            let known = self.sounds.entry(sound.0.id().clone()).or_default();
            if let Some(serves) = known.iter().find(|known| known.0.serves(&sound.0)) {
                *sound = serves.clone();
                continue;
            }
            let shorter = known
                .iter()
                .position(|known| !known.0.is_taken() && sound.0.serves(&known.0));
            match shorter {
                Some(i) if replace(&mut self.parts, &known[i], sound) => {
                    known[i] = sound.clone();
                }
                _ => known.push(sound.clone()),
            }
        }
        Arc::make_mut(planned).sounds = sounds;
    }

    /// Renders one sound: of those not rendered yet, nor being rendered on
    /// another thread, the one needed first when playing from sample `from`
    /// on. Gives false where there is none, though other threads may still
    /// be at theirs. What sounds only before `from` is left out.
    ///
    /// Meant to be called in a loop, on one thread or on several at once,
    /// but not on the audio thread: a sound takes some milliseconds. After
    /// an error, or a panic, the sound is there to be rendered again.
    pub fn render_next(&self, from: u64) -> Result<bool, Error> {
        let from = needed_from(self.cell(), from);
        loop {
            let next = self
                .parts
                .iter()
                .filter_map(|part| part.soonest(from, |slot| !slot.is_taken()))
                .min_by_key(|(at, _)| *at);
            match next {
                None => return Ok(false),
                Some((_, slot)) if slot.render(&self.levels)? => return Ok(true),
                Some(_) => {}
            }
        }
    }

    /// The sample up to which a [`Mixer`] that starts at `from` can be read
    /// now without stopping short, at most [`Timeline::samples`]; `from`
    /// where it cannot start yet.
    pub fn ready(&self, from: u64) -> u64 {
        readable(&self.parts, self.cell(), from)
            .min(self.samples())
            .max(from)
    }

    /// About how loud it is, before anything is rendered: the loudness of its
    /// loudest 400 ms in LUFS, negative infinity for silence. Taken from the
    /// notes of all its tracks at once, each as chiff's notes sound in
    /// general, and from finished audio as it is; how far it is off is in
    /// `doc/timeline.md`. The peak limit is not counted in.
    /// [`Timeline::measure`] gives it once rendered.
    pub fn estimate(&self) -> f64 {
        let mut estimate = Estimate::new(self.sample_rate, self.samples());
        for part in &self.parts {
            match &part.source {
                Source::Plan(planned) => estimate.add(&planned.plan, part.at, part.gain),
                Source::Audio { samples, .. } => estimate.add_audio(samples, part.at, part.gain),
            }
        }
        estimate.read()
    }

    /// How loud it is, as a mixer gives it; none before all of it is
    /// rendered ([`Timeline::estimate`] until then). It mixes the whole, so
    /// not on the audio thread.
    pub fn measure(&self) -> Option<Loudness> {
        if readable(&self.parts, self.cell(), 0) < self.samples() {
            return None;
        }
        let mut meter = Meter::new(self.sample_rate, self.channels());
        let mut mixer = self.mixer();
        let mut block = vec![0.0; self.sample_rate as usize * self.channels()];
        loop {
            let count = mixer.fill(&mut block);
            if count == 0 {
                break;
            }
            meter.add(&block[..count]);
        }
        let (loudest, peak) = meter.read();
        Some(Loudness { loudest, peak })
    }

    /// Samples in a cell of its limiter, none where it has none.
    fn cell(&self) -> Option<u64> {
        self.limited.then(|| limiter_cell(self.sample_rate) as u64)
    }

    /// 1, or 2 in stereo ([`Timeline::stereo`]).
    pub fn channels(&self) -> usize {
        1 + usize::from(self.stereo.is_some())
    }

    /// How many samples the latest side of a part is late.
    fn delay(&self) -> u64 {
        self.parts.iter().map(Placed::delay).max().unwrap_or(0)
    }

    /// Its rate, that of its parts.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The sample a part at `time` starts on, to [`Mixer::seek`] to; 0 for a
    /// time before 0.
    pub fn sample_at(&self, time: Micros) -> u64 {
        sample_at(time, self.sample_rate)
    }

    /// Samples from 0 to the end of the part that ends last.
    pub fn samples(&self) -> u64 {
        self.parts.iter().map(Placed::end).max().unwrap_or(0)
    }

    /// Samples from 0 to where the last note is let go, or to where finished
    /// audio ends if that is later: what follows in time, a repeat of the
    /// piece, say, starts here. Past it only releases sound, up to
    /// [`Timeline::samples`].
    pub fn held(&self) -> u64 {
        self.parts.iter().map(Placed::held).max().unwrap_or(0)
    }

    /// A mixer at its start, of the parts it has now: parts added later are
    /// not heard in it, but sounds rendered later are. Mixers share the
    /// samples and may be read on any threads at once.
    pub fn mixer(&self) -> Mixer {
        Mixer::new(self)
    }

    /// The largest absolute sample a [`Timeline::mixer`] gives from 0 to the
    /// end, 0 without samples: after the peak limit, or for an
    /// [`Timeline::unlimited`] timeline of the plain sum, which may be above
    /// 1. It mixes the whole piece, block by block, and keeps none of it.
    ///
    /// Where a sound is not rendered yet it stops as the mixer does, so
    /// that it tells of the piece only once all is ([`Timeline::ready`]).
    pub fn peak(&self) -> f32 {
        let mut mixer = self.mixer();
        let mut block = [0.0f32; PEAK_BLOCK];
        let mut peak = 0f64;
        loop {
            let count = mixer.fill(&mut block);
            if count == 0 {
                return peak as f32;
            }
            peak = peak.max(peak_of(&block[..count]));
        }
    }
}

/// Puts `new` in place of `old` in `parts`; not, giving false, where
/// something else holds a part of them, a mixer perhaps, which waits for
/// `old`.
fn replace(parts: &mut [Placed], old: &Shared, new: &Shared) -> bool {
    let mut holders = Vec::new();
    for part in parts {
        let Source::Plan(planned) = &mut part.source else {
            continue;
        };
        if planned.sounds.iter().any(|sound| sound.is(old)) {
            match Arc::get_mut(planned) {
                Some(planned) => holders.push(planned),
                None => return false,
            }
        }
    }
    for sound in holders.into_iter().flat_map(|held| &mut held.sounds) {
        if sound.is(old) {
            *sound = new.clone();
        }
    }
    true
}

/// Samples in a cell of the limiter, 1 ms.
fn limiter_cell(sample_rate: u32) -> usize {
    samples_for(Micros(1000), sample_rate) as usize
}

/// The first sample mixed to read from `from` on, through a limiter of
/// `cell`s if any.
fn needed_from(cell: Option<u64>, from: u64) -> u64 {
    cell.map_or(from, |cell| {
        (from / cell).saturating_sub(REACH.0 as u64) * cell
    })
}

/// The sample up to which `parts` can be read from `from` on, through a
/// limiter of `cell`s if any, before one needs a sound not rendered yet;
/// the highest number where none does.
fn readable(parts: &[Placed], cell: Option<u64>, from: u64) -> u64 {
    let from = needed_from(cell, from);
    let missing = parts
        .iter()
        .filter_map(|part| part.soonest(from, |slot| !slot.is_rendered()))
        .map(|(at, _)| at)
        .min();
    match (missing, cell) {
        (None, _) => u64::MAX,
        (Some(at), None) => at,
        (Some(at), Some(cell)) => (at / cell + 1).saturating_sub(REACH.1 as u64) * cell,
    }
}
