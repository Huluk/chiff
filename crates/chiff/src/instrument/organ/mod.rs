//! The organ: the ranks of the drawn stops in one additive tone, each
//! pipe speaking as its voice has it, measured data from a data package.

use core::ops::RangeInclusive;

use crate::math::{self, note_of};
use crate::pitch::Key;
use crate::random::{Random, seed_for, seed_of};
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::synth::additive::{Envelopes, FastFlutter, Tone, smooth_noise, synthesize_tone};
use crate::synth::curve::harmonic_curve_at;
use crate::synth::loudness::with_note_loudness;
use crate::time::{Micros, samples_for};

pub(crate) mod data;
mod pipes;
pub(crate) mod run;
#[cfg(test)]
mod tests;

pub use data::{Credit, OrganStops};
use data::{FlueVoice, ReedVoice};
use pipes::Gain;

/// The organ: a note sounds the stops of its registration, each rank of
/// pipes at its own pitch, in one tone. Needs the organ's stops,
/// published in `chiff-organ` (data CC BY-SA 4.0), in the renderer's
/// [`crate::Data`]; without them every organ sound is
/// [`crate::Error::MissingData`]; with them an empty registration is
/// [`crate::Error::InvalidRegistration`], then a chord or hit (not played)
/// is [`crate::Error::Unsupported`]. Plays a pitch from 1 Hz while the first
/// partial of a drawn rank lies below half the sample rate, a pitch whose
/// key lies outside its compass, [`Organ::COMPASS`], with the data of the
/// edge key; the ranks break back an octave where their pipes would grow
/// too small, and a rank whose partials all lie from half the rate drops
/// out while the others sound. The key a note is played on
/// ([`crate::Note::key`], unstable) decides its compass's edges, its
/// ranks' break-back and its reeds' levels; everything else follows its
/// pitch. A note ends at its length, faded over the pipes' 60 ms release
/// within it; a run joins its notes by the touch.
///
/// Fields may be added; each will be a small `Copy` value, so `Organ`
/// stays `Copy`, `Eq` and `Hash`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Organ {
    /// The stops drawn; by default [`Registration::LIGHT`]. An empty
    /// registration is [`crate::Error::InvalidRegistration`].
    pub registration: Registration,
    /// How a run joins its notes; a note alone is held for its length
    /// whatever the touch. By default [`OrganTouch::Legato`].
    pub touch: OrganTouch,
}

impl Organ {
    /// The written keys the organ plays, as MIDI note numbers (60 is C4):
    /// F1 to C7. A note's key is the one it is played on
    /// ([`crate::Note::key`]), else the nearest MIDI note to its pitch on
    /// the A4 = 440 Hz scale; a note whose key lies below plays with F1's
    /// data, above with C7's, at its own pitch.
    pub const COMPASS: RangeInclusive<u8> = Key::F1.midi()..=Key::C7.midi();

    pub fn registration(self, registration: Registration) -> Organ {
        Organ {
            registration,
            ..self
        }
    }

    pub fn touch(self, touch: OrganTouch) -> Organ {
        Organ { touch, ..self }
    }
}

/// How an organ run joins its notes (after Dupré and Marpurg). Either way,
/// a repeated pitch stops before the repeat: half the length of the note
/// before, at most the run's unit of value (its most common note length)
/// and 1 s, the note sounding at least 50 ms.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OrganTouch {
    /// Each note held into the next of another pitch, sounding on 80 ms
    /// past where it starts, as a pipe speaks on after its key; before a
    /// rest a note ends at its length, the last with the run. A note
    /// sounds at most 60 s: one of the longest length is not held on.
    #[default]
    Legato,
    /// Each note held for 0.8 of its length, before a rest and as the
    /// last too, at most as long as legato.
    Detached,
    /// Weak beats detached, the other notes legato: a note of a weight
    /// below 0.5 held 82 % of its length on a beat (from 0.3), 65 % on its
    /// first subdivision (from 0.15), 58 % finer, at least 50 ms
    /// (Tontreffer's `OrganTouch.articulated`). In `Style::Melody` and
    /// `Style::Harmony`; a run of it is [`crate::Error::Unsupported`].
    Articulated,
}

/// A stop: one rank of pipes, four for the mixture.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrganStop {
    Gedackt8,
    Principal8,
    Octave4,
    /// Never breaks back: an octave lower it would sound a fifth above
    /// the key, no partial of it.
    Quint2_2_3,
    /// An octave lower from C♯5 (MIDI 73) on, where it would sound above
    /// C7.
    Superoctave2,
    /// Four ranks (1⅓′, 1′, ⅔′, ½′), each an octave lower from a key of
    /// its own (C6, C5, G5, G4).
    MixtureIV,
    Trumpet8,
    Oboe8,
}

/// A rank of pipes: `footage` feet long, sounding 8 / `footage` times
/// the key's pitch, from the key `breaks_from` on, if any, an octave
/// lower.
pub(crate) struct Rank {
    footage: f64,
    breaks_from: Option<i32>,
}

const fn rank(footage: f64, breaks_from: Option<i32>) -> Rank {
    Rank {
        footage,
        breaks_from,
    }
}

impl OrganStop {
    /// Every stop, in the order they are drawn (the order of the tone's
    /// ranks).
    pub const ALL: &[OrganStop] = &[
        OrganStop::Gedackt8,
        OrganStop::Principal8,
        OrganStop::Octave4,
        OrganStop::Quint2_2_3,
        OrganStop::Superoctave2,
        OrganStop::MixtureIV,
        OrganStop::Trumpet8,
        OrganStop::Oboe8,
    ];

    /// The footage on its knob, in feet: 8, 4, 8/3, 2; the mixture's
    /// longest rank, 4/3.
    pub fn footage(self) -> f64 {
        self.ranks()[0].footage
    }

    /// The Trumpet and the Oboe; the others are flue stops.
    pub fn is_reed(self) -> bool {
        matches!(self, OrganStop::Trumpet8 | OrganStop::Oboe8)
    }

    pub(crate) const fn ranks(self) -> &'static [Rank] {
        const EIGHT: &[Rank] = &[rank(8.0, None)];
        const FOUR: &[Rank] = &[rank(4.0, None)];
        const QUINT: &[Rank] = &[rank(8.0 / 3.0, None)];
        const TWO: &[Rank] = &[rank(2.0, Some(73))];
        const MIXTURE: &[Rank] = &[
            rank(4.0 / 3.0, Some(84)),
            rank(1.0, Some(72)),
            rank(2.0 / 3.0, Some(79)),
            rank(1.0 / 2.0, Some(67)),
        ];
        match self {
            OrganStop::Gedackt8
            | OrganStop::Principal8
            | OrganStop::Trumpet8
            | OrganStop::Oboe8 => EIGHT,
            OrganStop::Octave4 => FOUR,
            OrganStop::Quint2_2_3 => QUINT,
            OrganStop::Superoctave2 => TWO,
            OrganStop::MixtureIV => MIXTURE,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// The stops drawn together: a set, so equal whatever the order they were
/// drawn in. Any stops but none sound together (a 4′ alone sounds an
/// octave up); none is [`crate::Error::InvalidRegistration`]. Its
/// `Debug` lists the stops, as `Registration[Gedackt8, Octave4]`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Registration {
    stops: u8,
}

const fn of(stops: &[OrganStop]) -> Registration {
    let mut bits = 0;
    let mut i = 0;
    while i < stops.len() {
        bits |= 1 << stops[i] as u8;
        i += 1;
    }
    Registration { stops: bits }
}

impl Registration {
    /// The Gedackt alone: round, covered.
    pub const SOFT: Registration = of(&[OrganStop::Gedackt8]);
    /// The Principal 8′ with the Octave 4′. The default.
    pub const LIGHT: Registration = of(&[OrganStop::Principal8, OrganStop::Octave4]);
    /// `LIGHT` with the Quint 2⅔′ and the Superoctave 2′.
    pub const BRIGHT: Registration = of(&[
        OrganStop::Principal8,
        OrganStop::Octave4,
        OrganStop::Quint2_2_3,
        OrganStop::Superoctave2,
    ]);
    /// `BRIGHT` with the Mixture IV.
    pub const PLENUM: Registration = of(&[
        OrganStop::Principal8,
        OrganStop::Octave4,
        OrganStop::Quint2_2_3,
        OrganStop::Superoctave2,
        OrganStop::MixtureIV,
    ]);
    /// The Trumpet 8′ alone: bright, brassy.
    pub const TRUMPET: Registration = of(&[OrganStop::Trumpet8]);
    /// The Oboe 8′ alone: soft, nasal.
    pub const OBOE: Registration = of(&[OrganStop::Oboe8]);
    /// The six above, from `SOFT` to `OBOE`.
    pub const PRESETS: &[Registration] = &[
        Registration::SOFT,
        Registration::LIGHT,
        Registration::BRIGHT,
        Registration::PLENUM,
        Registration::TRUMPET,
        Registration::OBOE,
    ];

    /// These stops; repeats count once.
    pub fn new(stops: &[OrganStop]) -> Registration {
        of(stops)
    }

    pub fn with(self, stop: OrganStop) -> Registration {
        Registration {
            stops: self.stops | 1 << stop.index(),
        }
    }

    pub fn without(self, stop: OrganStop) -> Registration {
        Registration {
            stops: self.stops & !(1 << stop.index()),
        }
    }

    pub fn contains(self, stop: OrganStop) -> bool {
        self.stops & 1 << stop.index() != 0
    }

    /// The stops drawn, in [`OrganStop::ALL`]'s order.
    pub fn stops(self) -> impl Iterator<Item = OrganStop> {
        OrganStop::ALL
            .iter()
            .copied()
            .filter(move |&stop| self.contains(stop))
    }

    pub fn is_empty(self) -> bool {
        self.stops == 0
    }

    /// The stops as a bit set, bit `n` for the stop at `n` in
    /// [`OrganStop::ALL`].
    pub(crate) fn bits(self) -> u8 {
        self.stops
    }
}

impl core::fmt::Debug for Registration {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Registration")?;
        f.debug_list().entries(self.stops()).finish()
    }
}

impl Default for Registration {
    fn default() -> Registration {
        Registration::LIGHT
    }
}

/// The place on the MIDI axis the organ's data by key is read at, for a
/// note at `hz` played on `key`: the key; without one, `hz`'s place.
/// A key outside [`Organ::COMPASS`] is read at its edge key.
pub(crate) fn key_of(hz: f64, key: Option<u8>) -> f64 {
    let (low, high) = (*Organ::COMPASS.start(), *Organ::COMPASS.end());
    if let Some(key) = key {
        return f64::from(key.clamp(low, high));
    }
    let note = note_of(hz);
    if note < f64::from(low) - 0.5 {
        f64::from(low)
    } else if note >= f64::from(high) + 0.5 {
        f64::from(high)
    } else {
        note
    }
}

/// How long the organ's notes take to fall silent, within their length.
const RELEASE: Micros = Micros(60_000);

/// Steps of the curves of the pipes' speech.
const SPEECH_STEP: Micros = Micros(5000);

/// The voice of the pipes of `stop` in `stops`.
enum Voice<'a> {
    Flue(&'a FlueVoice),
    Reed(&'a ReedVoice),
}

fn voice_of(stops: &OrganStops, stop: OrganStop) -> Voice<'_> {
    match stop {
        OrganStop::Gedackt8 => Voice::Flue(&stops.gedackt),
        OrganStop::Trumpet8 => Voice::Reed(&stops.trumpet),
        OrganStop::Oboe8 => Voice::Reed(&stops.oboe),
        _ => Voice::Flue(&stops.principal),
    }
}

/// Appends the note of `registration`, not empty, at `hz`, its data by
/// key read at `key`, a place on the MIDI axis in [`Organ::COMPASS`],
/// `length` long, at `rate`, to `out` at note loudness; returns how many
/// samples it appended. The first rank of the longest footage sounds the
/// pitch exactly, the others 1 to 2 cents off it, at a phase of their own,
/// both fixed for the key and rank, but a rank of a footage as an earlier
/// one's starts at its phase and lies 0.25 to 0.5 cents off it. `seed`
/// varies each rank's waver, the chiff's noise and the reeds' noise and
/// flicker.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_note(
    stops: &OrganStops,
    registration: Registration,
    hz: f64,
    key: f64,
    length: Micros,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let frequency = hz;
    let rate_hz = f64::from(rate);
    // parity: 4
    let note = seed_of(frequency);
    // parity: 70
    let noted = seed_for(note, seed);
    let samples = samples_for(length, rate);
    let count = samples as usize;
    let step = samples_for(SPEECH_STEP, rate) as usize;
    let points = count / step + 2;
    let mut harmonics = Vec::new();
    let mut ratios = Vec::new();
    let mut phases = Vec::new();
    let mut speech: Vec<(Gain, usize)> = Vec::new();
    let mut wavers: Vec<Vec<f64>> = Vec::new();
    let mut chiffs: Vec<(f64, f64)> = Vec::new();
    let mut between: Option<Vec<f64>> = None;
    let mut depths = Vec::new();
    let mut noises: Vec<([f64; 5], Gain)> = Vec::new();
    let mut lowest = f64::INFINITY;
    for tuned in tune(registration, key, note) {
        let Tuned {
            stop,
            index,
            place,
            ratio,
            phase,
        } = tuned;
        let drawn = stops.levels[stop.index()];
        let hz = frequency * ratio;
        let voice = voice_of(stops, stop);
        let level = from_db(
            drawn[index]
                + match voice {
                    Voice::Reed(reed) => pipes::reed_level_at(reed.levels, key),
                    Voice::Flue(_) => 0.0,
                },
        );
        let onset = match voice {
            Voice::Reed(reed) => Some(pipes::onset_at(reed.onset, note_of(hz))),
            Voice::Flue(_) => None,
        };
        let gain_of: Box<dyn Fn(usize) -> Gain> = match (&voice, &onset) {
            (Voice::Reed(_), Some(onset)) => Box::new(pipes::reed_speech(onset)),
            (Voice::Flue(flue), _) => Box::new(pipes::flue_speech(flue, hz)),
            (Voice::Reed(_), None) => unreachable!("a reed has its onset"),
        };
        // parity: 3
        wavers.push(smooth_noise(
            points,
            (rate_hz / step as f64).round() as u32,
            seed_for(64 + place, noted),
            pipes::WAVER_RATE,
        ));
        let waver = wavers.len() - 1;
        let (reed, curve) = match voice {
            Voice::Reed(reed) => (Some(reed), reed.harmonics),
            Voice::Flue(flue) => (None, flue.harmonics),
        };
        let depth_of = reed.map(|reed| pipes::flicker_at(reed.flicker, note_of(hz)));
        let shares = reed.map(|reed| pipes::rows_at(reed.noise, note_of(hz)));
        let mut noise = [0.0; 5];
        let mut power = 0.0;
        let amplitudes = harmonic_curve_at(curve, hz);
        for (n, &amplitude) in amplitudes.iter().enumerate() {
            let partial = (n + 1) as f64 * hz;
            if amplitude == 0.0 || partial >= rate_hz / 2.0 {
                continue;
            }
            let mut kept = amplitude * level;
            let share = shares
                .as_ref()
                .map_or(0.0, |shares| pipes::share_at(shares, partial));
            if share > 0.0 {
                noise[pipes::noise_band(partial)] += share * kept * kept / 2.0;
                kept *= math::sqrt(1.0 - share);
            }
            harmonics.push(kept);
            ratios.push((n + 1) as f64 * ratio);
            phases.push(
                (n + 1) as f64 * phase
                    + if reed.is_some() {
                        pipes::scattered(n)
                    } else {
                        0.0
                    },
            );
            depths.push(depth_of.as_ref().map_or(0.0, |depth| depth(n)));
            speech.push((gain_of(n), waver));
            power += math::pow(amplitude * level, 2.0) / 2.0;
        }
        if reed.is_some() {
            noises.push((noise, gain_of(8)));
        }
        if let Some(onset) = &onset {
            let scaled: Vec<f64> = amplitudes.iter().map(|&a| a * level).collect();
            between = sum(
                between,
                pipes::between_harmonics(onset, &scaled, hz, phase, gain_of(0), count, rate),
            );
        }
        if let Voice::Flue(_) = voice {
            chiffs.push((power, pipes::puff_at(stops.puff, note_of(hz))));
            lowest = math::min(lowest, hz);
        }
    }
    let seconds = step as f64 / rate_hz;
    let envelopes = Envelopes {
        step,
        gains: speech
            .iter()
            .map(|&(gain, waver)| {
                wavers[waver]
                    .iter()
                    .enumerate()
                    .map(|(j, &w)| gain.at(j as f64 * seconds) * (1.0 + pipes::WAVER_DEPTH * w))
                    .collect()
            })
            .collect(),
    };
    let chiff = pipes::chiff_of(
        &chiffs,
        lowest,
        pipes::CHIFF_LEVEL,
        samples - samples_for(RELEASE, rate),
        rate,
        seed_for(29, noted),
    );
    let added = sum(
        sum(chiff, between),
        pipes::reed_noise(&noises, count, step, rate, noted),
    );
    let mut tone = Tone::new(frequency, rate, length, &harmonics);
    tone.attack = Micros(0);
    tone.release = RELEASE;
    tone.envelopes = Some(envelopes);
    tone.fast_flutter = depths
        .iter()
        .any(|&depth| depth > 0.0)
        .then(|| FastFlutter {
            depths: depths.clone(),
            low: pipes::FLICKER_LOW,
            high: pipes::FLICKER_HIGH,
        });
    tone.phases = Some(&phases);
    tone.ratios = Some(&ratios);
    tone.added = added.as_deref();
    tone.seed = seed;
    let start = out.len();
    synthesize_tone(&tone, &mut scratch.values, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// A rank of a registration as tuned for a key: its stop, its index in
/// the stop, its place among all ranks, the ratio of its pitch to the
/// key's and its phase.
struct Tuned {
    stop: OrganStop,
    index: usize,
    place: i64,
    ratio: f64,
    phase: f64,
}

/// The ranks of `registration` at `key` (see [`key_of`]), drawn for
/// `note`, the pitch's seed, in the order they sound in the tone.
fn tune(registration: Registration, key: f64, note: i64) -> Vec<Tuned> {
    let exact = exact_rank(registration);
    let mut unisons: Vec<(f64, f64, f64)> = Vec::new();
    let mut ranks = Vec::new();
    for stop in registration.stops() {
        for (index, rank) in stop.ranks().iter().enumerate() {
            let first = exact == (stop, index);
            let place = (8 * stop.index() + index) as i64;
            // parity: 3
            let mut random = Random::new(seed_for(place, note));
            let off = if first {
                0.0
            } else {
                let sign = if random.next_bool() { 1.0 } else { -1.0 };
                sign * (1.0 + random.next_double())
            };
            let turned = if first {
                0.0
            } else {
                random.next_double() * 2.0 * core::f64::consts::PI
            };
            let unison = unisons
                .iter()
                .find(|(footage, ..)| *footage == rank.footage);
            let (cents, phase) = match unison {
                None => (off, turned),
                Some(&(_, cents, phase)) => (cents + off / 4.0, phase),
            };
            if unison.is_none() {
                unisons.push((rank.footage, cents, phase));
            }
            let footage = match rank.breaks_from {
                Some(from) if key > f64::from(from) - 0.5 => 2.0 * rank.footage,
                _ => rank.footage,
            };
            ranks.push(Tuned {
                stop,
                index,
                place,
                ratio: 8.0 / footage * math::pow(2.0, cents / 1200.0),
                phase,
            });
        }
    }
    ranks
}

/// Whether a note of `registration` at `hz`, finite, played on `key`
/// (see [`key_of`]), sounds at `rate`: whether the first partial of one
/// of its ranks lies below half of it.
pub(crate) fn sounds(registration: Registration, hz: f64, key: Option<u8>, rate: u32) -> bool {
    tune(registration, key_of(hz, key), seed_of(hz))
        .iter()
        .any(|tuned| hz * tuned.ratio < f64::from(rate) / 2.0)
}

/// The rank of `registration` that sounds the pitch exactly: the first of
/// the longest footage, in the order the stops are drawn.
fn exact_rank(registration: Registration) -> (OrganStop, usize) {
    let mut exact = (OrganStop::Gedackt8, usize::MAX);
    let mut longest = 0.0;
    for stop in registration.stops() {
        for (index, rank) in stop.ranks().iter().enumerate() {
            if rank.footage > longest {
                longest = rank.footage;
                exact = (stop, index);
            }
        }
    }
    exact
}

/// `a` and `b` added, as long as the longer; None where both are.
fn sum(a: Option<Vec<f64>>, b: Option<Vec<f64>>) -> Option<Vec<f64>> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (mut longer, shorter) = if a.len() >= b.len() { (a, b) } else { (b, a) };
            for (value, &more) in longer.iter_mut().zip(&shorter) {
                *value += more;
            }
            Some(longer)
        }
        (a, b) => a.or(b),
    }
}
