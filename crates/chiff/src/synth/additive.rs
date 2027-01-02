//! Additive tones. A tone may flutter, glide, drift and jitter, its
//! partials pulse and set in one after another, and its breath
//! ([`breath`]) follow it.

use core::f64::consts::{LN_2, PI};

use super::filters::{butterworth, filter_all_in_place};
use super::glide::{Approach, PitchStep, frequencies_at};
use super::loudness::{MAX_PEAK, note_loudness_gain, note_loudness_gain_of};
use super::{double_rate, render_rate, rise, white_noise};
use crate::math;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{peak_of, rms_of};
use crate::time::{Micros, samples_for};

mod breath;
mod flutter;
mod gains;
mod partials;
mod pitch;

pub(crate) use breath::{BreathOnset, FormantBreath, GatedBreath, Sigh};
pub(crate) use flutter::FastFlutter;
use flutter::{FAST_CONTROL_RATE, flickered, flutter_fast, on_harmonics, quadrature};
pub(crate) use gains::{PartialPulsing, bloom_band, bloom_envelopes, bloom_gain};
use gains::{held_points, partial_gains, pulsed_level, pulsed_power, restep};
use partials::{add_partials, add_quadrature_partials, level_of, power_of};

/// A vibrato: the pitch swings by up to `cents` at `rate` Hz from the
/// tone's start, there `from` of a cycle on (0: rising from the pitch),
/// fading in over `fade_in` after `delay`. Harmonic n
/// swings in level with it by up to a factor of n ^ `tilt`, brighter as
/// the pitch rises. It may calm down towards the end.
pub(crate) struct Swing {
    pub(crate) cents: f64,
    pub(crate) rate: f64,
    pub(crate) from: f64,
    pub(crate) delay: Micros,
    pub(crate) fade_in: Micros,
    pub(crate) calms: Option<Calming>,
    pub(crate) tilt: f64,
}

/// A vibrato calming down to `to` of its depth between two times into the tone.
#[derive(Clone, Copy)]
pub(crate) struct Calming {
    pub(crate) from: Micros,
    pub(crate) until: Micros,
    pub(crate) to: f64,
}

/// Where `swing` is from −1 to 1 at `seconds` into the tone, fading in
/// after its delay.
pub(crate) fn sway_at(swing: &Swing, seconds: f64) -> f64 {
    let since = seconds - swing.delay.0 as f64 / 1e6;
    if since < 0.0 {
        return 0.0;
    }
    let fade_in = swing.fade_in.0 as f64 / 1e6;
    let depth = if since < fade_in {
        rise(since / fade_in)
    } else {
        1.0
    };
    let calm = swing.calms.map_or(1.0, |calms| {
        let (from, until) = (calms.from.0 as f64 / 1e6, calms.until.0 as f64 / 1e6);
        let share = ((seconds - from) / (until - from)).clamp(0.0, 1.0);
        1.0 - (1.0 - calms.to) * rise(share)
    });
    depth * calm * (2.0 * PI * swing.rate * seconds + 2.0 * PI * swing.from).sin()
}

/// Rate in Hz of the control points of a partial's level without
/// envelopes.
const TONE_CONTROL_RATE: u32 = 200;

/// Partials more than 90 dB below the loudest are left out, as inaudible.
pub(crate) const INAUDIBLE: f64 = 3.1622776601683794e-5;

/// How far the slow movements of [`PartialPulsing`] and [`GatedBreath`]
/// wander at random, from 1.5 to 8 Hz.
const PULSE_LOW: f64 = 1.5;
const PULSE_HIGH: f64 = 8.0;

/// Natural log of 2 over 1200: cents to a natural exponent.
const LN2_PER_CENT: f64 = LN_2 / 1200.0;

/// Samples between control points at `sample_rate`.
fn control_step(sample_rate: u32) -> usize {
    (f64::from(sample_rate) / f64::from(TONE_CONTROL_RATE)).round() as usize
}

/// Volume curves of harmonics, one gain per `step` samples, linearly
/// interpolated in between: harmonic n follows `gains[n - 1]`, held at
/// its last.
pub(crate) struct Envelopes {
    pub(crate) step: usize,
    pub(crate) gains: Vec<Vec<f64>>,
}

/// Noise of the breath at a level against the RMS of a tone's harmonics.
pub(crate) enum Breath<'a> {
    Formant(FormantBreath<'a>),
    Gated(GatedBreath),
}

/// The arguments of an additive tone: at `frequency`, `duration` long
/// at `sample_rate`, harmonic n at `harmonics[n - 1]`, with
/// raised-cosine fades of `attack` and `release`.
///
/// Each harmonic wavers in level by up to `flutter` a few times a second;
/// `fast_flutter` roughens each, `pulsing` moves each slowly and
/// `envelopes` shape each. `breath` adds noise; a [`GatedBreath`] makes
/// the tone longer by its tail. `seed` gives all that is random another
/// course.
///
/// The pitch glides through `steps`, if any, starts off the note by
/// `approach`, if given, and swings with `vibrato`, if given; it wanders
/// slowly by up to `drift_cents`, around the note itself from 1.6 s on if
/// it settles (`drift_settles`). `jitter_cents` and `shimmer` vary
/// each period of the fundamental in length and level by up to that much,
/// the jitter starting `jitter_puff` times stronger again, fading with a
/// time constant of 30 ms. `breath_at` and `unsteady_at`, if given,
/// scale the level of a [`FormantBreath`] and the jitter and shimmer by
/// their value at the note sounding, each step at its own.
///
/// With `half_rate`, a tone without a [`GatedBreath`] is rendered at
/// [`render_rate`] and its envelopes step at that rate; it then has twice
/// as many samples as at that rate.
///
/// The tone is normalised to `peak`, or with `at_note_loudness` set to
/// note loudness, its peak at most −1 dBFS. With `reference`, it is as loud
/// as if it were that long, so that a longer tone begins as a shorter one
/// does: its loudness over that is worked out from the levels of its
/// partials ([`level_of`]), without its breath and what is `added`, and the
/// level of its breath, where it is shorter, estimated from what there is
/// of it. With `start_only`, a tone is made as the start of a longer one,
/// cut off at its end with no release and no tail.
///
/// Harmonic n starts at `phases[n - 1]`, if given, else at 0. `ratios`,
/// if given, sets entry n of `harmonics` to sound at `ratios[n]` times
/// `frequency` instead of n + 1 times, within [`MAX_TURN`] Hz of a whole
/// harmonic, which it then shares with others near it. `added`, if
/// given, is added to the tone from its start, before its fades and
/// normalisation.
pub(crate) struct Tone<'a> {
    pub(crate) frequency: f64,
    pub(crate) sample_rate: u32,
    pub(crate) duration: Micros,
    pub(crate) harmonics: &'a [f64],
    pub(crate) attack: Micros,
    pub(crate) release: Micros,
    pub(crate) peak: f64,
    pub(crate) flutter: f64,
    pub(crate) fast_flutter: Option<FastFlutter>,
    pub(crate) pulsing: Option<PartialPulsing>,
    pub(crate) envelopes: Option<Envelopes>,
    pub(crate) breath: Option<Breath<'a>>,
    pub(crate) vibrato: Option<Swing>,
    pub(crate) seed: i64,
    pub(crate) reference: Option<Micros>,
    pub(crate) at_note_loudness: bool,
    pub(crate) start_only: bool,
    pub(crate) phases: Option<&'a [f64]>,
    pub(crate) ratios: Option<&'a [f64]>,
    pub(crate) added: Option<&'a [f64]>,
    pub(crate) steps: &'a [PitchStep],
    pub(crate) approach: Option<Approach>,
    pub(crate) drift_cents: f64,
    pub(crate) drift_settles: bool,
    pub(crate) jitter_cents: f64,
    pub(crate) jitter_puff: f64,
    pub(crate) shimmer: f64,
    pub(crate) breath_at: Option<&'a dyn Fn(f64) -> f64>,
    pub(crate) unsteady_at: Option<&'a dyn Fn(f64) -> f64>,
    pub(crate) half_rate: bool,
}

impl<'a> Tone<'a> {
    /// The tone with the defaults: fades of 20 ms, peak 0.8,
    /// steady harmonics and pitch, no breath, seed 0.
    pub(crate) fn new(
        frequency: f64,
        sample_rate: u32,
        duration: Micros,
        harmonics: &'a [f64],
    ) -> Tone<'a> {
        Tone {
            frequency,
            sample_rate,
            duration,
            harmonics,
            attack: Micros::from_millis(20),
            release: Micros::from_millis(20),
            peak: 0.8,
            flutter: 0.0,
            fast_flutter: None,
            pulsing: None,
            envelopes: None,
            breath: None,
            vibrato: None,
            seed: 0,
            reference: None,
            at_note_loudness: false,
            start_only: false,
            phases: None,
            ratios: None,
            added: None,
            steps: &[],
            approach: None,
            drift_cents: 0.0,
            drift_settles: false,
            jitter_cents: 0.0,
            jitter_puff: 0.0,
            shimmer: 0.0,
            breath_at: None,
            unsteady_at: None,
            half_rate: false,
        }
    }
}

/// `tone` rendered and appended to `out`:
/// harmonics more than [`INAUDIBLE`] below the loudest and those at or
/// above Nyquist left out. `values` is a work buffer.
pub(crate) fn synthesize_tone(tone: &Tone, values: &mut Vec<f64>, out: &mut Vec<f32>) {
    let sample_rate = tone.sample_rate;
    let frequency = tone.frequency;
    let gated = match &tone.breath {
        Some(Breath::Gated(breath)) if breath.level > 0.0 => Some(breath),
        _ => None,
    };
    debug_assert!(
        tone.reference.is_none() || !tone.half_rate,
        "a reference is measured at the full rate"
    );
    debug_assert!(
        tone.reference.is_none() || tone.steps.is_empty() || tone.drift_cents == 0.0,
        "a drift is centred on each note of steps over the whole tone"
    );
    let rate = if tone.half_rate && gated.is_none() {
        render_rate(sample_rate)
    } else {
        sample_rate
    };
    let length = samples_for(tone.duration, rate) as usize;
    let measured = tone
        .reference
        .map_or(length, |reference| samples_for(reference, rate) as usize);
    let total = length;
    debug_assert!(
        tone.reference.is_none() || tone.at_note_loudness,
        "worked out is the loudness of a tone"
    );
    values.clear();
    values.resize(total, 0.0);
    let vibrato = tone
        .vibrato
        .as_ref()
        .filter(|vibrato| vibrato.cents != 0.0 && total > 0);
    let sway: Option<Vec<f64>> = vibrato.map(|vibrato| {
        let step = control_step(rate) / 5;
        let at = |j: usize| sway_at(vibrato, (j * step) as f64 / f64::from(rate));
        between(
            &(0..total / step + 2).map(at).collect::<Vec<_>>(),
            step,
            total,
        )
    });
    let tilt = tone.vibrato.as_ref().map_or(0.0, |vibrato| vibrato.tilt);
    let notes = (tone.breath_at.is_some() || tone.unsteady_at.is_some())
        .then(|| frequencies_at(frequency, tone.steps, total, rate));
    let scale_by = |at: &dyn Fn(f64) -> f64| by_note(notes.as_deref().unwrap_or_default(), at);
    let unsteady = tone.unsteady_at.map(scale_by);
    let steady = tone.steps.is_empty()
        && sway.is_none()
        && tone.drift_cents == 0.0
        && tone.jitter_cents == 0.0
        && tone.approach.is_none();
    let bend = (!steady)
        .then(|| pitch::pitch_curve(tone, total, rate, sway.as_deref(), unsteady.as_deref()));
    let fine = (tone.fast_flutter.is_some() || tone.ratios.is_some())
        .then(|| (f64::from(rate) / FAST_CONTROL_RATE).round() as usize);
    let restepped = match (fine, &tone.envelopes) {
        (Some(fine), Some(envelopes)) => Some(restep(envelopes, fine)),
        _ => None,
    };
    let curves = restepped.as_ref().or(tone.envelopes.as_ref());
    let step = fine
        .or(tone.envelopes.as_ref().map(|envelopes| envelopes.step))
        .unwrap_or_else(|| control_step(rate));
    let points = total.max(measured) / step + 2;
    let measured_points = measured / step + 2;
    let control_rate = (f64::from(rate) / step as f64).round() as u32;
    // On past the end of a tone shorter than its reference.
    let control_sway: Option<Vec<f64>> = vibrato.map(|vibrato| {
        (0..points)
            .map(|j| sway_at(vibrato, (j * step) as f64 / f64::from(rate)))
            .collect()
    });
    let control_cents: Option<Vec<f64>> = match (vibrato, &control_sway, &tone.pulsing) {
        (Some(vibrato), Some(sway), Some(_)) => {
            Some(sway.iter().map(|&at| vibrato.cents * at).collect())
        }
        _ => None,
    };
    let loudest = tone
        .harmonics
        .iter()
        .fold(0.0, |m, a| math::max(m, a.abs()));
    let audible: Vec<f64> = tone
        .harmonics
        .iter()
        .map(|&amplitude| {
            if amplitude.abs() < INAUDIBLE * loudest {
                0.0
            } else {
                amplitude
            }
        })
        .collect();
    let noted = seed_for(seed_of(frequency), tone.seed);
    let held = held_points(measured, rate, step);
    let pulses: Vec<Option<Vec<f64>>> = audible
        .iter()
        .enumerate()
        .map(|(index, &amplitude)| match &tone.pulsing {
            Some(pulsing) if amplitude != 0.0 => Some(pulsed_level(
                pulsing,
                index,
                control_cents.as_deref(),
                points,
                measured_points,
                control_rate,
                held,
                seed_for(-10 - index as i64, noted),
            )),
            _ => None,
        })
        .collect();
    let gains: Vec<Option<Vec<f64>>> = audible
        .iter()
        .enumerate()
        .map(|(index, &amplitude)| {
            if amplitude == 0.0 {
                return None;
            }
            partial_gains(
                points,
                control_rate,
                tone.flutter,
                seed_for(index as i64, tone.seed),
                control_sway.as_deref(),
                tilt * ((index + 1) as f64).ln(),
                pulses[index].as_deref(),
                curves.map(|curves| curves.gains[index].as_slice()),
            )
        })
        .collect();
    let level = |power: &dyn Fn(usize, usize) -> Option<f64>| {
        tone.reference
            .map(|_| level_of(power, frequency, rate, step, measured))
    };
    let worked_out;
    match (&tone.fast_flutter, tone.ratios) {
        (_, Some(ratios)) => {
            let heard: Vec<f64> = audible
                .iter()
                .enumerate()
                .map(|(n, &amplitude)| {
                    if ratios
                        .get(n)
                        .is_some_and(|&ratio| ratio * frequency < f64::from(rate) / 2.0)
                    {
                        amplitude
                    } else {
                        0.0
                    }
                })
                .collect();
            let (sines, cosines) = match &tone.fast_flutter {
                None => quadrature(&heard, &gains, tone.phases, points),
                Some(fast) => flickered(
                    &heard,
                    fast,
                    &gains,
                    tone.phases,
                    points,
                    measured_points,
                    control_rate,
                    noted,
                ),
            };
            let (sines, cosines) = on_harmonics(&sines, &cosines, ratios, frequency, rate, step);
            worked_out = level(&power_of(&sines, &cosines));
            add_quadrature_partials(
                values,
                rate,
                frequency,
                bend.as_deref(),
                &sines,
                &cosines,
                step,
            );
        }
        (None, None) => {
            let gains: Vec<Option<&[f64]>> = gains.iter().map(Option::as_deref).collect();
            worked_out = level(&|n, j| {
                let &amplitude = audible.get(n)?;
                let gain = gains[n].map_or(1.0, |gains| gains[j]);
                Some((amplitude * gain).powi(2))
            });
            add_partials(
                values,
                rate,
                frequency,
                &audible,
                bend.as_deref(),
                tone.phases,
                &gains,
                step,
            );
        }
        (Some(fast), None) => {
            let (sines, cosines) = flutter_fast(
                &audible,
                fast,
                &gains,
                tone.phases,
                f64::from(rate) / 2.0 / frequency,
                points,
                measured_points,
                control_rate,
                noted,
            );
            worked_out = level(&power_of(&sines, &cosines));
            add_quadrature_partials(
                values,
                rate,
                frequency,
                bend.as_deref(),
                &sines,
                &cosines,
                step,
            );
        }
    }
    if tone.shimmer > 0.0 {
        let cycles = smooth_noise(total, rate, seed_for(-3, tone.seed), frequency);
        for (i, value) in values.iter_mut().enumerate() {
            let unsteady = unsteady.as_ref().map_or(1.0, |unsteady| unsteady[i]);
            *value *= 1.0 + tone.shimmer * unsteady * cycles[i];
        }
    }
    if let Some(Breath::Formant(breath)) = &tone.breath
        && breath.level > 0.0
    {
        breath::add_formant_breath(
            values,
            rate,
            frequency,
            breath,
            measured,
            worked_out.as_ref().map(|level| level.rms),
            bend.as_deref(),
            sway.as_deref().map(|sway| (sway, tilt * 4f64.ln())),
            tone.breath_at.map(scale_by).as_deref(),
            tone.seed,
            tone.steps,
        );
    }
    if let Some(added) = tone.added {
        debug_assert!(rate == sample_rate, "added at half the rate");
        for (value, &more) in values.iter_mut().zip(added).take(length) {
            *value += more;
        }
    }
    let open = gated.map(|breath| {
        let swell = tone
            .pulsing
            .as_ref()
            .map(|_| (pulsed_power(&audible, &pulses, points), step));
        breath::gated_breath(
            values,
            rate,
            frequency,
            breath,
            measured,
            worked_out.as_ref().map(|level| level.rms),
            tone.attack,
            bend.as_deref(),
            tone.vibrato.as_ref(),
            swell
                .as_ref()
                .map(|(power, step)| (power.as_slice(), *step)),
            noted,
            tone.start_only,
        )
    });
    let attack_within = tone
        .reference
        .map(|reference| samples_for(reference, sample_rate) as usize);
    let ended = |tone_values: Vec<f64>, at: usize, cut: bool| {
        let ending = if cut { Micros(0) } else { tone.release };
        let mut faded_tone = if rate == sample_rate {
            tone_values
        } else {
            double_rate(&tone_values)
        };
        faded(
            &mut faded_tone,
            sample_rate,
            tone.attack,
            ending,
            attack_within,
        );
        let (Some(open), Some(breath)) = (&open, gated) else {
            return faded_tone;
        };
        let tail = if cut {
            0
        } else {
            samples_for(breath.tail, sample_rate) as usize
        };
        if open.len() < at + tail {
            return with_breath(faded_tone, open);
        }
        let mut both = breath::ended_breath(open, at, tail, ending, sample_rate);
        for (sum, &value) in both.iter_mut().zip(&faded_tone) {
            *sum += value;
        }
        both
    };
    let output = ended(core::mem::take(values), length, tone.start_only);
    let gain = match worked_out {
        Some(level) => note_loudness_gain(level.loudest, peak_of(&output)),
        None if tone.at_note_loudness => {
            note_loudness_gain_of(&output, sample_rate, &mut Vec::new())
        }
        None => peak_gain(&output, tone.peak),
    };
    let most = if tone.at_note_loudness {
        MAX_PEAK
    } else {
        tone.peak
    };
    scaled(&output, math::min(gain, peak_gain(&output, most)), out);
    *values = output;
}

/// `count` samples linearly interpolated between `points`, `step` samples
/// apart.
fn between(points: &[f64], step: usize, count: usize) -> Vec<f64> {
    let mut values = Vec::with_capacity(count + step);
    for pair in points.windows(2) {
        let slope = (pair[1] - pair[0]) / step as f64;
        values.extend((0..step).map(|i| pair[0] + slope * i as f64));
    }
    values.truncate(count);
    values
}

/// `scale` at each of `notes`, taken once for each stretch of one value.
fn by_note(notes: &[f64], scale: &dyn Fn(f64) -> f64) -> Vec<f64> {
    let (mut last, mut value) = (f64::NAN, 1.0);
    notes
        .iter()
        .map(|&note| {
            if note != last {
                last = note;
                value = scale(note);
            }
            value
        })
        .collect()
}

/// `tone` with `breath` added from its start, as far as either goes.
fn with_breath(mut tone: Vec<f64>, breath: &[f64]) -> Vec<f64> {
    for (value, &noise) in tone.iter_mut().zip(breath) {
        *value += noise;
    }
    tone
}

/// Smooth random values between −1 and 1 at `sample_rate`, heading for a
/// new one about `rate` times a second.
pub(crate) fn smooth_noise(length: usize, sample_rate: u32, seed: i64, rate: f64) -> Vec<f64> {
    let mut random = Random::new(seed);
    let step = (f64::from(sample_rate) / rate).round() as usize;
    let curve: Vec<f64> = (0..step)
        .map(|phase| rise(phase as f64 / step as f64))
        .collect();
    let mut from = random.next_double() * 2.0 - 1.0;
    let mut to = random.next_double() * 2.0 - 1.0;
    let mut values = vec![0.0; length];
    for (i, value) in values.iter_mut().enumerate() {
        let phase = i % step;
        if phase == 0 && i > 0 {
            from = to;
            to = random.next_double() * 2.0 - 1.0;
        }
        *value = from + (to - from) * curve[phase];
    }
    values
}

/// `length` values of noise at `sample_rate` from `low` to `high` Hz, each
/// edge of fourth order, at an RMS of 1 over the first `measured`, drawn
/// from `seed`.
fn band_noise(
    length: usize,
    sample_rate: u32,
    seed: i64,
    low: f64,
    high: f64,
    measured: usize,
) -> Vec<f64> {
    let mut noise = white_noise(length, seed);
    let high_pass = butterworth(low, sample_rate, true);
    let low_pass = butterworth(
        math::min(high, 0.4 * f64::from(sample_rate)),
        sample_rate,
        false,
    );
    filter_all_in_place(&[high_pass, high_pass, low_pass, low_pass], &mut noise);
    let rms = rms_of(&noise, measured.min(length));
    if rms == 0.0 {
        return noise;
    }
    for value in &mut noise {
        *value /= rms;
    }
    noise
}

/// Appends `values` to `out`, faded out over `release` along a raised
/// cosine and normalised to `peak`, for a tone rendered at
/// `sample_rate`, without an attack.
pub(crate) fn finish_tone(
    values: &mut [f64],
    sample_rate: u32,
    release: Micros,
    peak: f64,
    out: &mut Vec<f32>,
) {
    faded(values, sample_rate, Micros(0), release, None);
    scaled(values, peak_gain(values, peak), out);
}

/// `values` with raised-cosine fades of `attack` and `release`: the
/// release at most half of them, the attack at most half of the first
/// `attack_within`, else of them all.
fn faded(
    values: &mut [f64],
    sample_rate: u32,
    attack: Micros,
    release: Micros,
    attack_within: Option<usize>,
) {
    let length = values.len();
    let attack_length =
        (samples_for(attack, sample_rate) as usize).min(attack_within.unwrap_or(length) / 2);
    let release_length = (samples_for(release, sample_rate) as usize).min(length / 2);
    for (i, value) in values.iter_mut().enumerate() {
        *value *= envelope(i, length, attack_length, release_length);
    }
}

fn envelope(i: usize, length: usize, fade_in: usize, fade_out: usize) -> f64 {
    let left = length - 1 - i;
    (if i < fade_in {
        rise(i as f64 / fade_in as f64)
    } else {
        1.0
    }) * (if left < fade_out {
        rise(left as f64 / fade_out as f64)
    } else {
        1.0
    })
}

/// The gain that brings the peak of `values` to `peak`, 0 if silent.
pub(crate) fn peak_gain(values: &[f64], peak: f64) -> f64 {
    let max = peak_of(values);
    if max == 0.0 { 0.0 } else { peak / max }
}

/// Appends `values` times `gain` to `out`.
fn scaled(values: &[f64], gain: f64, out: &mut Vec<f32>) {
    out.extend(values.iter().map(|&v| (v * gain) as f32));
}
