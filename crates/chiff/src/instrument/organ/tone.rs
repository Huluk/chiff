//! A note of the organ: the ranks of its registration in one tone.

use super::data::{FlueVoice, ReedVoice};
use super::pipes::{self, Gain};
use super::ranks::{Tuned, tune};
use super::{Organ, OrganStop, OrganStops, Swell, swell};
use crate::math::{self, note_of};
use crate::random::{seed_for, seed_of};
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::synth::additive::{Envelopes, FastFlutter, Tone, smooth_noise, synthesize_tone};
use crate::synth::attack_point;
use crate::synth::curve::{harmonic_curve_at, value_at};
use crate::synth::loudness::LEVEL_REFERENCE;
use crate::time::{Micros, samples_for};

/// How long the organ's notes take to fall silent, within their length.
const RELEASE: Micros = Micros(60_000);

/// Steps of the curves of the pipes' speech.
const SPEECH_STEP: Micros = Micros(5000);

/// The voice of the pipes of `stop` in `stops`.
pub(super) enum Voice<'a> {
    Flue(&'a FlueVoice),
    Reed(&'a ReedVoice),
}

pub(super) fn voice_of(stops: &OrganStops, stop: OrganStop) -> Voice<'_> {
    match stop {
        OrganStop::Gedackt8 => Voice::Flue(&stops.gedackt),
        OrganStop::Octave4 => Voice::Flue(&stops.octave),
        OrganStop::Quint2_2_3 => Voice::Flue(&stops.quint),
        OrganStop::Superoctave2 => Voice::Flue(&stops.superoctave),
        OrganStop::Bourdon16 => Voice::Flue(&stops.bourdon),
        OrganStop::Flute4 => Voice::Flue(&stops.flute),
        OrganStop::Trumpet8 => Voice::Reed(&stops.trumpet),
        OrganStop::Oboe8 => Voice::Reed(&stops.oboe),
        OrganStop::Krummhorn8 => Voice::Reed(&stops.krummhorn),
        OrganStop::Principal8 | OrganStop::MixtureIV => Voice::Flue(&stops.principal),
    }
}

/// Appends the note of `organ`, its registration not empty, its box open as far as `swell`, at `hz`, its data by
/// key read at `key`, a place on the MIDI axis in [`Organ::COMPASS`],
/// `length` long, at `rate`, to `out` at note loudness, quieter as its swell box closes; returns how many
/// samples it appended. The first rank of the longest footage sounds the
/// pitch exactly, the others 1 to 2 cents off it, at a phase of their own,
/// both fixed for the key and rank, but a rank of a footage as an earlier
/// one's starts at its phase and lies 0.25 to 0.5 cents off it. `seed`
/// varies how a flue pipe's partials drift and a reed wavers, the wind's
/// and the chiff's noise and the reeds' noise and
/// flicker.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_note(
    stops: &OrganStops,
    organ: Organ,
    swell: Swell,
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
    // The partials lie on those of the longest pipe, an octave below the key
    // for a 16′: the tone has none below its own pitch.
    let longest = organ
        .registration
        .stops()
        .map(OrganStop::footage)
        .fold(8.0, f64::max);
    let below = longest / 8.0;
    let note = seed_of(frequency);
    let noted = seed_for(note, seed);
    let count = samples_for(length, rate) as usize;
    let step = samples_for(SPEECH_STEP, rate) as usize;
    // Its level is worked out over the reference, however short it is.
    let reference = samples_for(LEVEL_REFERENCE, rate) as usize;
    let points = count.max(reference) / step + 3;
    let mut harmonics = Vec::new();
    let mut ratios = Vec::new();
    let mut phases = Vec::new();
    // How each partial speaks, the course it drifts on and how far, in dB
    // where that is at 1; None for a reed's, which waver as one.
    let mut speech: Vec<(Gain, usize, Option<f64>)> = Vec::new();
    let mut winds = Vec::new();
    let mut wavers: Vec<Vec<f64>> = Vec::new();
    let mut chiffs: Vec<(f64, f64)> = Vec::new();
    let mut between: Option<Vec<f64>> = None;
    let mut depths = Vec::new();
    let mut noises: Vec<([f64; 5], Gain)> = Vec::new();
    let mut lowest = f64::INFINITY;
    for tuned in tune(organ.registration, key, note) {
        let voice = voice_of(stops, tuned.stop);
        let level = level_of(stops, &tuned, &voice, key, frequency * tuned.ratio);
        let Tuned {
            place,
            ratio,
            phase,
            ..
        } = tuned;
        let hz = frequency * ratio;
        let onset = match voice {
            Voice::Reed(reed) => Some(pipes::onset_at(reed.onset, note_of(hz))),
            Voice::Flue(_) => None,
        };
        let gain_of: Box<dyn Fn(usize) -> Gain> = match (&voice, &onset) {
            (Voice::Reed(_), Some(onset)) => Box::new(pipes::reed_speech(onset)),
            (Voice::Flue(flue), _) => Box::new(pipes::flue_speech(flue, hz)),
            (Voice::Reed(_), None) => unreachable!("a reed has its onset"),
        };
        let course = |seed| {
            let rate = (rate_hz / step as f64).round() as u32;
            smooth_noise(points, rate, seed, pipes::WAVER_RATE)
        };
        let own = seed_for(64 + place, noted);
        let drift = match voice {
            Voice::Reed(_) => {
                wavers.push(course(own));
                None
            }
            Voice::Flue(flue) => Some(pipes::drift_of(flue, hz)),
        };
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
                kept *= (1.0 - share).sqrt();
            }
            harmonics.push(kept);
            ratios.push((n + 1) as f64 * ratio * below);
            phases.push(
                (n + 1) as f64 * phase
                    + if reed.is_some() {
                        pipes::scattered(n)
                    } else {
                        0.0
                    },
            );
            depths.push(depth_of.as_ref().map_or(0.0, |depth| depth(n)));
            if drift.is_some() {
                wavers.push(course(seed_for(n as i64, own)));
            }
            let drift = drift.as_ref().map(|drift| drift(n));
            speech.push((gain_of(n), wavers.len() - 1, drift));
            power += (amplitude * level).powf(2.0) / 2.0;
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
        if let Voice::Flue(flue) = voice {
            winds.push(pipes::wind_at(flue, hz, power, gain_of(0)));
            chiffs.push((power, pipes::puff_at(stops.puff, note_of(hz))));
            lowest = math::min(lowest, hz);
        }
    }
    let seconds = step as f64 / rate_hz;
    let envelopes = Envelopes {
        step,
        gains: speech
            .iter()
            .map(|&(gain, waver, drift)| {
                let wavered = |w: f64| match drift {
                    Some(drift) => from_db(drift * w),
                    None => 1.0 + pipes::WAVER_DEPTH * w,
                };
                let at = |(j, &w): (usize, &f64)| gain.at(j as f64 * seconds) * wavered(w);
                wavers[waver].iter().enumerate().map(at).collect()
            })
            .collect(),
    };
    let chiff = pipes::chiff_of(
        &chiffs,
        lowest,
        pipes::CHIFF_LEVEL,
        rate,
        seed_for(29, noted),
    );
    let wind = pipes::wind_of(&winds, count, step, rate, seed_for(30, noted));
    let added = sum(
        sum(sum(chiff, wind), between),
        pipes::reed_noise(&noises, count, step, rate, noted),
    );
    let mut tone = Tone::new(frequency / below, rate, length, &harmonics);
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
    tone.reference = Some(LEVEL_REFERENCE);
    tone.at_note_loudness = true;
    let start = out.len();
    synthesize_tone(&tone, &mut scratch.values, out);
    let sounding = &mut out[start..];
    swell::through(stops, swell, rate, &mut scratch.values, sounding);
    out.len() - start
}

/// When a note of `organ` as [`render_note`]'s is heard to start: as the ranks
/// drawn speak together, their chiff and the swell box aside.
pub(crate) fn attack_point(
    stops: &OrganStops,
    organ: Organ,
    hz: f64,
    key: f64,
    rate: u32,
) -> Micros {
    let mut amplitudes = Vec::new();
    let mut gains: Vec<Gain> = Vec::new();
    for tuned in tune(organ.registration, key, seed_of(hz)) {
        let hz = hz * tuned.ratio;
        let voice = voice_of(stops, tuned.stop);
        let level = level_of(stops, &tuned, &voice, key, hz);
        let (gain_of, harmonics): (Box<dyn Fn(usize) -> Gain>, _) = match voice {
            Voice::Reed(reed) => (
                Box::new(pipes::reed_speech(&pipes::onset_at(
                    reed.onset,
                    note_of(hz),
                ))),
                reed.harmonics,
            ),
            Voice::Flue(flue) => (Box::new(pipes::flue_speech(flue, hz)), flue.harmonics),
        };
        for (n, amplitude) in harmonic_curve_at(harmonics, hz).into_iter().enumerate() {
            if (n + 1) as f64 * hz < f64::from(rate) / 2.0 {
                amplitudes.push(amplitude * level);
                gains.push(gain_of(n));
            }
        }
    }
    attack_point::of_partials(
        &amplitudes,
        |n, seconds| gains[n].at(seconds),
        Micros(1_000_000),
    )
}

/// How loud the rank `tuned` of `voice` sounds at `key`, its pipe there at `hz`.
fn level_of(stops: &OrganStops, tuned: &Tuned, voice: &Voice, key: f64, hz: f64) -> f64 {
    from_db(
        stops.levels[tuned.stop.index()][tuned.index]
            + match voice {
                Voice::Reed(reed) => pipes::reed_level_at(reed.levels, key),
                Voice::Flue(flue) => value_at(flue.levels, note_of(hz)),
            },
    )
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
