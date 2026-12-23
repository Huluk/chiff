//! Additive tones. A tone may flutter, glide, drift and jitter, its
//! partials pulse and set in one after another, and its breath
//! ([`breath`]) follow it.

use core::f64::consts::{LN_2, LN_10, PI, SQRT_2};

use super::filters::{Biquad, butterworth};
use super::glide::{Approach, PitchStep, frequencies_at};
use super::loudness::{MAX_PEAK, note_loudness_gain_of};
use super::{double_rate, render_rate, rise, white_noise};
use crate::math;
use crate::random::{Random, seed_for, seed_of, shuffle};
use crate::signal::{peak_of, rms_of};
use crate::time::{Micros, samples_for};

mod breath;
mod pitch;

pub(crate) use breath::{BreathOnset, FormantBreath, GatedBreath};

/// A vibrato: the pitch swings by up to `cents` at `rate` Hz from the
/// tone's start, there `from` of a cycle on (0: rising from the pitch),
/// fading in over `fade_in` after `delay`. Harmonic n
/// swings in level with it by up to a factor of n ^ `tilt`, brighter as
/// the pitch rises.
pub(crate) struct Swing {
    pub(crate) cents: f64,
    pub(crate) rate: f64,
    pub(crate) from: f64,
    pub(crate) delay: Micros,
    pub(crate) fade_in: Micros,
    pub(crate) tilt: f64,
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
    depth * math::sin(2.0 * PI * swing.rate * seconds + 2.0 * PI * swing.from)
}

/// Rate in Hz of the control points of a partial's level without
/// envelopes.
const TONE_CONTROL_RATE: u32 = 200;

/// Rate in Hz of the control points of a partial's level with a
/// [`FastFlutter`], whose fluctuation it carries up to a few hundred Hz.
const FAST_CONTROL_RATE: f64 = 1000.0;

/// Partials more than 90 dB below the loudest are left out, as inaudible.
pub(crate) const INAUDIBLE: f64 = 3.1622776601683794e-5;

/// How much longer than its reference a tone is rendered at least, so
/// that its levels between control points near the reference's end are
/// as in a longer one.
const PAST_REFERENCE: Micros = Micros(10_000);

/// How far the slow movements of [`PartialPulsing`] and [`GatedBreath`]
/// wander at random, from 1.5 to 8 Hz.
const PULSE_LOW: f64 = 1.5;
const PULSE_HIGH: f64 = 8.0;

/// Natural log of 10 over 20: dB to a natural exponent.
const LN10_PER_20: f64 = LN_10 / 20.0;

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

/// How the harmonics of a tone move slowly: harmonic n swells by
/// `db_per_cent[n - 1]` dB per cent of a vibrato's pitch and wanders at
/// random from 1.5 to 8 Hz by `wander[n - 1]` dB peak to peak, each on its
/// own course, those beyond a list as its last. Each keeps its mean power
/// while the note is held.
pub(crate) struct PartialPulsing {
    pub(crate) db_per_cent: Vec<f64>,
    pub(crate) wander: Vec<f64>,
}

/// A fast flutter of each partial: its level and phase
/// fluctuating at random from `low` to `high` Hz, each partial on its
/// own course, partial n by `depths[n - 1]` of its level RMS and as many
/// radians RMS, those beyond the list by its last.
pub(crate) struct FastFlutter {
    pub(crate) depths: Vec<f64>,
    pub(crate) low: f64,
    pub(crate) high: f64,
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
/// note loudness, its peak at most −1 dBFS. With `reference`, it is
/// measured as if it were that long, and rendered that long at least, so
/// a longer tone begins as a shorter one does. With `start_only`, a tone
/// is made as the start of a longer one, cut off at its end with no
/// release and no tail, and measured as that longer one is; one shorter
/// than its reference is made only as long as it is, its levels over the
/// reference estimated from there.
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
    let total = match tone.reference {
        None => length,
        Some(_) => length.max(measured + samples_for(PAST_REFERENCE, rate) as usize),
    };
    debug_assert!(
        !tone.start_only || tone.reference.is_some(),
        "the start of a tone is measured over its reference"
    );
    let short = tone.start_only && length < measured;
    values.clear();
    values.resize(total, 0.0);
    let vibrato = tone
        .vibrato
        .as_ref()
        .filter(|vibrato| vibrato.cents != 0.0 && total > 0);
    let sway: Option<Vec<f64>> = vibrato.map(|vibrato| {
        (0..total)
            .map(|i| sway_at(vibrato, i as f64 / f64::from(rate)))
            .collect()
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
    let points = total / step + 2;
    let measured_points = measured / step + 2;
    let control_rate = (f64::from(rate) / step as f64).round() as u32;
    // parity: 45
    let control_sway: Option<Vec<f64>> = sway.as_ref().map(|sway| {
        (0..points)
            .map(|j| sway[(j * step).min(total - 1)])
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
    // parity: 4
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
                tilt * math::ln((index + 1) as f64),
                pulses[index].as_deref(),
                curves.map(|curves| curves.gains[index].as_slice()),
            )
        })
        .collect();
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
        // parity: 100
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
            bend.as_deref(),
            sway.as_deref().map(|sway| (sway, tilt * math::ln(4.0))),
            tone.breath_at.map(scale_by).as_deref(),
            tone.seed,
            short.then_some(length),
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
            tone.attack,
            bend.as_deref(),
            tone.vibrato.as_ref(),
            swell
                .as_ref()
                .map(|(power, step)| (power.as_slice(), *step)),
            noted,
            short.then_some(length),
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
            // parity: 101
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
    let output = match tone.reference {
        None => ended(core::mem::take(values), length, tone.start_only),
        Some(_) => ended(values[..length].to_vec(), length, tone.start_only),
    };
    let measured_tone;
    let heard = if length == measured && !tone.start_only {
        &output
    } else {
        measured_tone = ended(values[..measured].to_vec(), measured, false);
        &measured_tone
    };
    let gain = if tone.at_note_loudness {
        // parity: 43
        note_loudness_gain_of(heard, sample_rate, &mut Vec::new())
    } else {
        peak_gain(heard, tone.peak)
    };
    let most = if tone.at_note_loudness {
        MAX_PEAK
    } else {
        tone.peak
    };
    // parity: 7
    scaled(&output, math::min(gain, peak_gain(&output, most)), out);
    if tone.reference.is_none() {
        *values = output;
    }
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

/// A biquad's state as [`filter_in_place`](super::filters::filter_in_place)
/// runs it, one sample at a time.
pub(super) struct Section {
    filter: Biquad,
    state: [f64; 4],
}

impl From<Biquad> for Section {
    fn from(filter: Biquad) -> Section {
        Section {
            filter,
            state: [0.0; 4],
        }
    }
}

impl Section {
    /// The filter's output for `x`, the next sample.
    pub(super) fn pass(&mut self, x: f64) -> f64 {
        let Biquad { b0, b1, b2, a1, a2 } = self.filter;
        let [x1, x2, y1, y2] = self.state;
        let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        self.state = [x, x1, y, y1];
        y
    }
}

/// Smooth random values between −1 and 1 at `sample_rate`, heading for a
/// new one about `rate` times a second.
pub(crate) fn smooth_noise(length: usize, sample_rate: u32, seed: i64, rate: f64) -> Vec<f64> {
    // parity: 3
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
    let mut sections = [high_pass, high_pass, low_pass, low_pass].map(Section::from);
    for value in &mut noise {
        *value = sections
            .iter_mut()
            .fold(*value, |x, section| section.pass(x));
    }
    let rms = rms_of(&noise, measured.min(length));
    if rms == 0.0 {
        return noise;
    }
    for value in &mut noise {
        *value /= rms;
    }
    noise
}

/// Gains of one partial at `points` control points at `control_rate`, or
/// None if it keeps its level: wavering by up to ±`flutter` to a new value
/// about five times a second with randomness from `seed`, swinging by a
/// factor of e ^ (`tilt` × `sway`), times `pulse` and following
/// `envelope`, held at its last.
#[allow(clippy::too_many_arguments)]
fn partial_gains(
    points: usize,
    control_rate: u32,
    flutter: f64,
    seed: i64,
    sway: Option<&[f64]>,
    tilt: f64,
    pulse: Option<&[f64]>,
    envelope: Option<&[f64]>,
) -> Option<Vec<f64>> {
    let swings = sway.filter(|_| tilt != 0.0);
    if flutter == 0.0 && swings.is_none() && pulse.is_none() && envelope.is_none() {
        return None;
    }
    let mut gains = vec![1.0; points];
    if flutter != 0.0 {
        let wavering = smooth_noise(points, control_rate, seed, 5.0);
        for (gain, &w) in gains.iter_mut().zip(&wavering) {
            *gain *= 1.0 + flutter * w;
        }
    }
    if let Some(sway) = swings {
        for (gain, &at) in gains.iter_mut().zip(sway) {
            *gain *= math::exp(tilt * at);
        }
    }
    if let Some(pulse) = pulse {
        for (gain, &p) in gains.iter_mut().zip(pulse) {
            *gain *= p;
        }
    }
    if let Some(envelope) = envelope {
        for (j, gain) in gains.iter_mut().enumerate() {
            *gain *= envelope[j.min(envelope.len() - 1)];
        }
    }
    Some(gains)
}

/// The level of harmonic `index` + 1 as `pulsing` moves it, at `points`
/// control points at `control_rate`: its wander drawn from `seed`, as
/// loud over the first `measured` points as anywhere, at a mean power of
/// 1 over the points of `held`, swelling with `cents`, the vibrato's
/// offset at each point, if given.
#[allow(clippy::too_many_arguments)]
fn pulsed_level(
    pulsing: &PartialPulsing,
    index: usize,
    cents: Option<&[f64]>,
    points: usize,
    measured: usize,
    control_rate: u32,
    held: (usize, usize),
    seed: i64,
) -> Vec<f64> {
    let at = |values: &[f64]| {
        if values.is_empty() {
            0.0
        } else {
            values[index.min(values.len() - 1)]
        }
    };
    let swell = at(&pulsing.db_per_cent);
    let spread = at(&pulsing.wander) / (2.0 * SQRT_2);
    let random = (spread != 0.0)
        .then(|| band_noise(points, control_rate, seed, PULSE_LOW, PULSE_HIGH, measured));
    let mut level: Vec<f64> = (0..points)
        .map(|j| {
            let db = swell * cents.map_or(0.0, |cents| cents[j])
                + spread * random.as_ref().map_or(0.0, |r| r[j]);
            math::exp(db * LN10_PER_20)
        })
        .collect();
    of_unit_power(&mut level, held);
    level
}

/// How much the pulses of the partials of `amplitudes` move the power of
/// their sum at `points` control points.
fn pulsed_power(amplitudes: &[f64], pulses: &[Option<Vec<f64>>], points: usize) -> Vec<f64> {
    let mut power = vec![0.0; points];
    let mut total = 0.0;
    for (&amplitude, pulse) in amplitudes.iter().zip(pulses) {
        let Some(pulse) = pulse else { continue };
        let weight = amplitude * amplitude;
        total += weight;
        for (p, &level) in power.iter_mut().zip(pulse) {
            *p += weight * level * level;
        }
    }
    for p in &mut power {
        *p = if total == 0.0 { 1.0 } else { *p / total };
    }
    power
}

/// The control points, `step` samples apart, of a tone `length` samples
/// long at `sample_rate` over which its slow movements keep their power:
/// from 0.5 s to 0.4 s before its end, or all of it where that leaves less
/// than 0.1 s.
fn held_points(length: usize, sample_rate: u32, step: usize) -> (usize, usize) {
    let rate = f64::from(sample_rate);
    let from = (0.5 * rate).round() as i64;
    let to = length as i64 - (0.4 * rate).round() as i64;
    let (start, end) = if to - from < (0.1 * rate).round() as i64 {
        (0, length as i64)
    } else {
        (from, to)
    };
    let step = step as i64;
    (
        (start / step) as usize,
        (start / step + 1).max(end / step) as usize,
    )
}

/// `values` scaled to a mean square of 1 over the indices of `span`.
fn of_unit_power(values: &mut [f64], (from, to): (usize, usize)) {
    let mut sum = 0.0;
    for &value in &values[from..to] {
        sum += value * value;
    }
    if sum == 0.0 {
        return;
    }
    let scale = 1.0 / math::sqrt(sum / (to - from) as f64);
    for value in values {
        *value *= scale;
    }
}

/// `envelopes` with a gain each `step` samples, as interpolated between
/// theirs.
fn restep(envelopes: &Envelopes, step: usize) -> Envelopes {
    let from = envelopes.step;
    let curve = |given: &Vec<f64>| {
        let count = if given.is_empty() {
            0
        } else {
            (given.len() - 1) * from / step + 1
        };
        (0..count)
            .map(|j| {
                let point = (j * step) as f64 / from as f64;
                let before = point.floor() as usize;
                let after = (before + 1).min(given.len() - 1);
                given[before] + (given[after] - given[before]) * (point - before as f64)
            })
            .collect()
    };
    Envelopes {
        step,
        gains: envelopes.gains.iter().map(curve).collect(),
    }
}

/// Steps of the curves of [`bloom_envelopes`].
const BLOOM_STEP: Micros = Micros(5000);

/// Volume curves of the `harmonics` partials of a note at `frequency`
/// that set in after `bloom`, in seconds, of the partial's Hz and the
/// note's: each partial rises as a raised cosine from its delay over as
/// long again, held at full level after.
pub(crate) fn bloom_envelopes(
    bloom: impl Fn(f64, f64) -> f64,
    frequency: f64,
    harmonics: usize,
    sample_rate: u32,
) -> Envelopes {
    let step = samples_for(BLOOM_STEP, sample_rate) as usize;
    let seconds = step as f64 / f64::from(sample_rate);
    let gains = (1..=harmonics)
        .map(|n| {
            let delay = bloom(n as f64 * frequency, frequency);
            if delay <= 0.0 {
                return vec![1.0];
            }
            let mut curve = Vec::new();
            let mut j = 0;
            while j as f64 * seconds <= 2.0 * delay + seconds {
                curve.push(rise(((j as f64 * seconds - delay) / delay).clamp(0.0, 1.0)));
                j += 1;
            }
            curve
        })
        .collect();
    Envelopes { step, gains }
}

/// Weight of a partial at `hz` in a bloom whose middle partials, from
/// `low` to `high` Hz, come latest: falling as a raised cosine over
/// `below` octaves under them and `above` octaves over them.
pub(crate) fn bloom_band(hz: f64, low: f64, high: f64, below: f64, above: f64) -> f64 {
    // parity: 7
    let octaves = |from: f64, to: f64| math::ln(to / from) / core::f64::consts::LN_2;
    if hz < low {
        return rise((1.0 - octaves(hz, low) / below).clamp(0.0, 1.0));
    }
    if hz > high {
        return rise((1.0 - octaves(high, hz) / above).clamp(0.0, 1.0));
    }
    1.0
}

/// The partials of `amplitudes` below the `below`th as
/// [`add_quadrature_partials`] takes them: their `gains`, if any, at
/// `points` control points at `control_rate`, times 1 + d m, with d p of
/// that a quarter period ahead. d is the partial's depth in `flutter`, m
/// and p noise of RMS 1 in its band over the first `measured` points,
/// drawn from `seed`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
fn flutter_fast(
    amplitudes: &[f64],
    flutter: &FastFlutter,
    gains: &[Option<Vec<f64>>],
    phases: Option<&[f64]>,
    below: f64,
    points: usize,
    measured: usize,
    control_rate: u32,
    seed: i64,
) -> (Vec<Option<Vec<f64>>>, Vec<Option<Vec<f64>>>) {
    let FastFlutter { depths, low, high } = flutter;
    let mut sines = vec![None; amplitudes.len()];
    let mut cosines = vec![None; amplitudes.len()];
    let mut n = 0;
    while n < amplitudes.len() && ((n + 1) as f64) < below {
        if amplitudes[n] == 0.0 {
            n += 1;
            continue;
        }
        let phase = phases.map_or(0.0, |phases| phases[n]);
        let a = amplitudes[n] * math::cos(phase);
        let b = amplitudes[n] * math::sin(phase);
        let depth = if depths.is_empty() {
            0.0
        } else {
            depths[n.min(depths.len() - 1)]
        };
        let course = |k: usize| {
            band_noise(
                points,
                control_rate,
                seed_for(k as i64, seed),
                *low,
                *high,
                measured,
            )
        };
        let (m, p) = (course(2 * n), course(2 * n + 1));
        let level = gains[n].as_deref();
        let mut sine = vec![0.0; points];
        let mut cosine = vec![0.0; points];
        for j in 0..points {
            let g = level.map_or(1.0, |level| level[j]);
            let (along, across) = (g * (1.0 + depth * m[j]), g * depth * p[j]);
            sine[j] = along * a - across * b;
            cosine[j] = along * b + across * a;
        }
        sines[n] = Some(sine);
        cosines[n] = Some(cosine);
        n += 1;
    }
    (sines, cosines)
}

/// How far apart in seconds the courses of [`flickered`] start in its
/// noise.
const COURSE_SPACING: f64 = 0.05;

/// How far in Hz a ratio of a [`Tone`] may set a partial from a whole
/// harmonic, so that its phase, turning against the harmonic, turns by
/// less than a 20th of a cycle between control points.
const MAX_TURN: f64 = FAST_CONTROL_RATE / 20.0;

/// Sine and cosine parts of partials, per partial, `None` where silent.
type Quadrature = (Vec<Option<Vec<f64>>>, Vec<Option<Vec<f64>>>);

/// The partials of `amplitudes`, starting at `phases` if given, as
/// [`add_quadrature_partials`] takes them: their `gains`, if any, at
/// `points` control points.
fn quadrature(
    amplitudes: &[f64],
    gains: &[Option<Vec<f64>>],
    phases: Option<&[f64]>,
    points: usize,
) -> Quadrature {
    let mut sines = vec![None; amplitudes.len()];
    let mut cosines = vec![None; amplitudes.len()];
    for (n, &amplitude) in amplitudes.iter().enumerate() {
        if amplitude == 0.0 {
            continue;
        }
        let phase = phases.map_or(0.0, |phases| phases[n]);
        let (a, b) = (amplitude * math::cos(phase), amplitude * math::sin(phase));
        let (sine, cosine) = match &gains[n] {
            None => (vec![a; points], vec![b; points]),
            Some(level) => (
                level[..points].iter().map(|&g| g * a).collect(),
                level[..points].iter().map(|&g| g * b).collect(),
            ),
        };
        sines[n] = Some(sine);
        cosines[n] = Some(cosine);
    }
    (sines, cosines)
}

/// The partials of `amplitudes` with `flutter` as [`flutter_fast`] makes
/// them, but their courses windows of one noise in its band, at offsets at
/// least [`COURSE_SPACING`] apart in a random order, each scaled to an RMS
/// of 1 over its first `measured` points: one noise for the tone instead
/// of two for each partial.
#[allow(clippy::too_many_arguments)]
fn flickered(
    amplitudes: &[f64],
    flutter: &FastFlutter,
    gains: &[Option<Vec<f64>>],
    phases: Option<&[f64]>,
    points: usize,
    measured: usize,
    control_rate: u32,
    seed: i64,
) -> Quadrature {
    let FastFlutter { depths, low, high } = flutter;
    let depth_of = |n: usize| {
        if depths.is_empty() {
            0.0
        } else {
            depths[n.min(depths.len() - 1)]
        }
    };
    let steady: Vec<f64> = amplitudes
        .iter()
        .enumerate()
        .map(|(n, &amplitude)| if depth_of(n) == 0.0 { amplitude } else { 0.0 })
        .collect();
    let (mut sines, mut cosines) = quadrature(&steady, gains, phases, points);
    let flickering: Vec<usize> = (0..amplitudes.len())
        .filter(|&n| amplitudes[n] != 0.0 && depth_of(n) != 0.0)
        .collect();
    if flickering.is_empty() {
        return (sines, cosines);
    }
    let spacing = (COURSE_SPACING * f64::from(control_rate)).round() as usize;
    let courses = 2 * flickering.len();
    let length = points + courses * spacing;
    let noise = band_noise(length, control_rate, seed, *low, *high, length);
    let mut offsets: Vec<usize> = (0..courses).map(|k| k * spacing).collect();
    // parity: 3
    shuffle(&mut offsets, &mut Random::new(seed));
    let span = measured.min(points);
    let scale_at = |offset: usize| {
        let mut sum = 0.0;
        for value in &noise[offset..offset + span] {
            sum += value * value;
        }
        if sum == 0.0 {
            0.0
        } else {
            math::sqrt(span as f64 / sum)
        }
    };
    for (k, &n) in flickering.iter().enumerate() {
        let phase = phases.map_or(0.0, |phases| phases[n]);
        let a = amplitudes[n] * math::cos(phase);
        let b = amplitudes[n] * math::sin(phase);
        let (m, p) = (offsets[2 * k], offsets[2 * k + 1]);
        let (along, across) = (depth_of(n) * scale_at(m), depth_of(n) * scale_at(p));
        let level = gains[n].as_deref();
        let mut sine = vec![0.0; points];
        let mut cosine = vec![0.0; points];
        for j in 0..points {
            let g = level.map_or(1.0, |level| level[j]);
            let (x, y) = (g * (1.0 + along * noise[m + j]), g * across * noise[p + j]);
            sine[j] = x * a - y * b;
            cosine[j] = x * b + y * a;
        }
        sines[n] = Some(sine);
        cosines[n] = Some(cosine);
    }
    (sines, cosines)
}

/// The partials of `sines` and `cosines`, partial n at `ratios[n]` times
/// `hz`, as [`add_quadrature_partials`] takes them at `hz`: each on the
/// harmonic nearest its ratio, its phase turning steadily by the rest, at
/// control points `step` samples apart at `sample_rate`; those on one
/// harmonic summed, those at or above Nyquist left out. A ratio further
/// from a whole harmonic than [`MAX_TURN`] Hz, or below the first, is
/// held there.
fn on_harmonics(
    sines: &[Option<Vec<f64>>],
    cosines: &[Option<Vec<f64>>],
    ratios: &[f64],
    hz: f64,
    sample_rate: u32,
    step: usize,
) -> Quadrature {
    let half = f64::from(sample_rate) / 2.0;
    let count = ratios.len().min(sines.len());
    let (mut highest, mut stride) = (0, 0);
    for n in 0..count {
        if let Some(sine) = &sines[n]
            && ratios[n] * hz < half
        {
            highest = highest.max((ratios[n].round() as usize).max(1));
            stride = stride.max(sine.len());
        }
    }
    let mut widths: Vec<Option<usize>> = vec![None; highest];
    let mut flat_sine = vec![0.0; highest * stride];
    let mut flat_cosine = vec![0.0; highest * stride];
    for n in 0..count {
        let ratio = ratios[n];
        let (Some(sine), Some(cosine)) = (&sines[n], &cosines[n]) else {
            continue;
        };
        if ratio * hz >= half {
            continue;
        }
        let whole = (ratio.round() as usize).max(1);
        let rest = (ratio - whole as f64) * hz;
        let turn =
            2.0 * PI * rest.clamp(-MAX_TURN, MAX_TURN) * step as f64 / f64::from(sample_rate);
        let points = sine.len();
        widths[whole - 1].get_or_insert(points);
        let base = (whole - 1) * stride;
        let (along, across) = (math::cos(turn), math::sin(turn));
        let (mut c, mut s) = (1.0, 0.0);
        for j in 0..points {
            flat_sine[base + j] += sine[j] * c - cosine[j] * s;
            flat_cosine[base + j] += sine[j] * s + cosine[j] * c;
            let next = c * along - s * across;
            s = s * along + c * across;
            c = next;
        }
    }
    let cut = |flat: &[f64], h: usize| {
        widths[h].map(|width| flat[h * stride..h * stride + width].to_vec())
    };
    (
        (0..highest).map(|h| cut(&flat_sine, h)).collect(),
        (0..highest).map(|h| cut(&flat_cosine, h)).collect(),
    )
}

/// Adds partials n + 1 of `hz` given by their sine and cosine parts,
/// `sines[n]` and `cosines[n]`, one per `step` samples, linearly
/// interpolated in between, to `into`; those at or above Nyquist left
/// out. `bend` shifts the frequency by that fraction per sample. As
/// [`add_partials`], four samples side by side.
// parity: 7
fn add_quadrature_partials(
    into: &mut [f64],
    sample_rate: u32,
    hz: f64,
    bend: Option<&[f64]>,
    sines: &[Option<Vec<f64>>],
    cosines: &[Option<Vec<f64>>],
    step: usize,
) {
    let rate = f64::from(sample_rate);
    let mut count = 0;
    for (n, sine) in sines.iter().enumerate() {
        if (n + 1) as f64 * hz >= rate / 2.0 {
            break;
        }
        if sine.is_some() {
            count = n + 1;
        }
    }
    if count == 0 {
        return;
    }
    let mut on_sine = vec![0.0; count];
    let mut on_cosine = vec![0.0; count];
    let mut sine_slope = vec![0.0; count];
    let mut cosine_slope = vec![0.0; count];
    let omega = 2.0 * PI * hz / rate;
    let length = into.len();
    let after = |phase: f64, i: usize| {
        let next = match bend {
            None => phase + omega,
            Some(bend) => phase + omega * (1.0 + bend[i]),
        };
        if next > PI { next - 2.0 * PI } else { next }
    };
    let mut phase = 0.0;
    let (mut from, mut j) = (0, 0);
    while from < length {
        for n in 0..count {
            if let (Some(sine), Some(cosine)) = (&sines[n], &cosines[n]) {
                on_sine[n] = sine[j];
                sine_slope[n] = (sine[j + 1] - sine[j]) / step as f64;
                on_cosine[n] = cosine[j];
                cosine_slope[n] = (cosine[j + 1] - cosine[j]) / step as f64;
            }
        }
        let to = length.min(from + step);
        let mut i = from;
        while i < to {
            let width = 4.min(to - i);
            let samples = width as f64;
            let p0 = phase;
            let p1 = after(p0, i);
            let p2 = if width > 1 { after(p1, i + 1) } else { p1 };
            let p3 = if width > 2 { after(p2, i + 2) } else { p2 };
            phase = if width > 3 { after(p3, i + 3) } else { p3 };
            let (k0, k1) = (2.0 * math::cos(p0), 2.0 * math::cos(p1));
            let (k2, k3) = (2.0 * math::cos(p2), 2.0 * math::cos(p3));
            let (mut s0, mut s1) = (math::sin(p0), math::sin(p1));
            let (mut s2, mut s3) = (math::sin(p2), math::sin(p3));
            let (mut c0, mut c1, mut c2, mut c3) = (k0 / 2.0, k1 / 2.0, k2 / 2.0, k3 / 2.0);
            let (mut s_before0, mut s_before1, mut s_before2, mut s_before3) = (0.0, 0.0, 0.0, 0.0);
            let (mut c_before0, mut c_before1, mut c_before2, mut c_before3) = (1.0, 1.0, 1.0, 1.0);
            let (mut sum0, mut sum1, mut sum2, mut sum3) = (0.0, 0.0, 0.0, 0.0);
            for n in 0..count {
                let (a, b) = (on_sine[n], on_cosine[n]);
                let (da, db) = (sine_slope[n], cosine_slope[n]);
                sum0 += a * s0 + b * c0;
                sum1 += (a + da) * s1 + (b + db) * c1;
                sum2 += (a + 2.0 * da) * s2 + (b + 2.0 * db) * c2;
                sum3 += (a + 3.0 * da) * s3 + (b + 3.0 * db) * c3;
                on_sine[n] = a + samples * da;
                on_cosine[n] = b + samples * db;
                let mut next = k0 * s0 - s_before0;
                s_before0 = s0;
                s0 = next;
                next = k1 * s1 - s_before1;
                s_before1 = s1;
                s1 = next;
                next = k2 * s2 - s_before2;
                s_before2 = s2;
                s2 = next;
                next = k3 * s3 - s_before3;
                s_before3 = s3;
                s3 = next;
                next = k0 * c0 - c_before0;
                c_before0 = c0;
                c0 = next;
                next = k1 * c1 - c_before1;
                c_before1 = c1;
                c1 = next;
                next = k2 * c2 - c_before2;
                c_before2 = c2;
                c2 = next;
                next = k3 * c3 - c_before3;
                c_before3 = c3;
                c3 = next;
            }
            into[i] += sum0;
            if width > 1 {
                into[i + 1] += sum1;
            }
            if width > 2 {
                into[i + 2] += sum2;
            }
            if width > 3 {
                into[i + 3] += sum3;
            }
            i += 4;
        }
        from += step;
        j += 1;
    }
}

/// Adds the harmonics of `hz` to `values`, harmonic n at `amplitudes[n -
/// 1]`, starting at `phases[n - 1]` if given, else at 0. `bend` shifts
/// the frequency by that fraction per sample. The level of harmonic n
/// follows `gains[n - 1]`, if given, one per `step` samples, linearly
/// interpolated in between. Harmonics at or above Nyquist are left out.
///
/// Sine and cosine of the fundamental's phase are taken once per sample,
/// those of the harmonics follow by the recurrence sin((n+1)p) = 2 cos p
/// sin(np) − sin((n−1)p); four samples side by side.
// parity: 7
#[allow(clippy::too_many_arguments)]
fn add_partials(
    values: &mut [f64],
    sample_rate: u32,
    hz: f64,
    amplitudes: &[f64],
    bend: Option<&[f64]>,
    phases: Option<&[f64]>,
    gains: &[Option<&[f64]>],
    step: usize,
) {
    let rate = f64::from(sample_rate);
    let mut count = 0;
    for (index, &amplitude) in amplitudes.iter().enumerate() {
        if (index + 1) as f64 * hz >= rate / 2.0 {
            break;
        }
        if amplitude != 0.0 {
            count = index + 1;
        }
    }
    if count == 0 {
        return;
    }
    let mut on_sine = vec![0.0; count];
    let mut on_cosine = vec![0.0; count];
    for n in 0..count {
        let phase = phases.map_or(0.0, |phases| phases[n]);
        on_sine[n] = amplitudes[n] * math::cos(phase);
        on_cosine[n] = amplitudes[n] * math::sin(phase);
    }
    let mut gain = vec![1.0; count];
    let mut slope = vec![0.0; count];
    let omega = 2.0 * PI * hz / rate;
    let length = values.len();
    let after = |phase: f64, i: usize| {
        let next = match bend {
            None => phase + omega,
            Some(bend) => phase + omega * (1.0 + bend[i]),
        };
        if next > PI { next - 2.0 * PI } else { next }
    };

    let mut phase = 0.0;
    let (mut from, mut j) = (0, 0);
    while from < length {
        for n in 0..count {
            if let Some(points) = gains[n] {
                gain[n] = points[j];
                slope[n] = (points[j + 1] - points[j]) / step as f64;
            }
        }
        let to = length.min(from + step);
        let mut i = from;
        while i < to {
            let width = 4.min(to - i);
            let samples = width as f64;
            let p0 = phase;
            let p1 = after(p0, i);
            let p2 = if width > 1 { after(p1, i + 1) } else { p1 };
            let p3 = if width > 2 { after(p2, i + 2) } else { p2 };
            phase = if width > 3 { after(p3, i + 3) } else { p3 };
            let (k0, k1) = (2.0 * math::cos(p0), 2.0 * math::cos(p1));
            let (k2, k3) = (2.0 * math::cos(p2), 2.0 * math::cos(p3));
            let (mut s0, mut s1) = (math::sin(p0), math::sin(p1));
            let (mut s2, mut s3) = (math::sin(p2), math::sin(p3));
            let (mut c0, mut c1, mut c2, mut c3) = (k0 / 2.0, k1 / 2.0, k2 / 2.0, k3 / 2.0);
            let (mut s_before0, mut s_before1, mut s_before2, mut s_before3) = (0.0, 0.0, 0.0, 0.0);
            let (mut c_before0, mut c_before1, mut c_before2, mut c_before3) = (1.0, 1.0, 1.0, 1.0);
            let (mut sum0, mut sum1, mut sum2, mut sum3) = (0.0, 0.0, 0.0, 0.0);
            for n in 0..count {
                let (a, b) = (on_sine[n], on_cosine[n]);
                let (g, lift) = (gain[n], slope[n]);
                sum0 += g * (a * s0 + b * c0);
                sum1 += (g + lift) * (a * s1 + b * c1);
                sum2 += (g + 2.0 * lift) * (a * s2 + b * c2);
                sum3 += (g + 3.0 * lift) * (a * s3 + b * c3);
                gain[n] = g + samples * lift;
                let mut next = k0 * s0 - s_before0;
                s_before0 = s0;
                s0 = next;
                next = k1 * s1 - s_before1;
                s_before1 = s1;
                s1 = next;
                next = k2 * s2 - s_before2;
                s_before2 = s2;
                s2 = next;
                next = k3 * s3 - s_before3;
                s_before3 = s3;
                s3 = next;
                next = k0 * c0 - c_before0;
                c_before0 = c0;
                c0 = next;
                next = k1 * c1 - c_before1;
                c_before1 = c1;
                c1 = next;
                next = k2 * c2 - c_before2;
                c_before2 = c2;
                c2 = next;
                next = k3 * c3 - c_before3;
                c_before3 = c3;
                c3 = next;
            }
            values[i] += sum0;
            if width > 1 {
                values[i + 1] += sum1;
            }
            if width > 2 {
                values[i + 2] += sum2;
            }
            if width > 3 {
                values[i + 3] += sum3;
            }
            i += 4;
        }
        from += step;
        j += 1;
    }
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
// parity: 5
fn scaled(values: &[f64], gain: f64, out: &mut Vec<f32>) {
    out.extend(values.iter().map(|&v| (v * gain) as f32));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{BIT_EXACT, double, fields, int, libm_matches, sound_miss};
    use crate::instrument::plain_tone::PLAIN_HARMONICS;
    use crate::synth::formant::Formant;

    const SYNTH: &str = include_str!("../../fixtures/synth.txt");

    /// The tone before its gain: bit for bit on the fixtures' platform,
    /// elsewhere within 2^-20, relative.
    #[test]
    fn fades_as_dart() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "faded") {
            let mut values = Vec::new();
            let tone = Tone::new(
                double(line[2]),
                int(line[1]) as u32,
                Micros(int(line[3])),
                &PLAIN_HARMONICS,
            );
            synthesize_tone(&tone, &mut values, &mut Vec::new());
            let case = line[..4].join(" ");
            assert_eq!(values.len(), line.len() - 4, "{case}");
            for (k, (&got, want)) in values.iter().zip(&line[4..]).enumerate() {
                assert!(libm_matches(got, double(want)), "{case}, {k}: {got:e}");
            }
            checked += 1;
        }
        assert_eq!(checked, 1);
    }

    fn step(hz: f64, end_ms: i64, glide_ms: i64) -> PitchStep {
        PitchStep {
            frequency: hz,
            end: Micros::from_millis(end_ms),
            glide: Micros::from_millis(glide_ms),
        }
    }

    fn formants(of: [(f64, f64); 4]) -> Vec<Formant> {
        of.map(|(hz, bandwidth)| Formant { hz, bandwidth }).into()
    }

    /// The tone of the fixtures' case `name`, as the fixture script makes
    /// it.
    fn toned(name: &str, rate: u32, hz: f64, length: Micros, seed: i64) -> Vec<f32> {
        let a = formants([
            (700.0, 80.0),
            (1220.0, 90.0),
            (2600.0, 120.0),
            (3300.0, 150.0),
        ]);
        let u = formants([
            (320.0, 60.0),
            (800.0, 70.0),
            (2500.0, 110.0),
            (3300.0, 150.0),
        ]);
        let legato = [
            step(220.0, 0, 0),
            step(293.66, 350, 80),
            step(246.94, 700, 80),
            step(246.94, 800, 0),
        ];
        let gliding = [
            step(220.0, 0, 0),
            step(261.63, 150, 60),
            step(196.0, 220, 40),
        ];
        let (on_legato, on_gliding) = (
            [a.clone(), u.clone(), a.clone(), u.clone()],
            [a.clone(), u.clone(), a.clone()],
        );
        let breath_scale = |hz: f64| 1.0 + (hz - 220.0) / 400.0;
        let unsteady_scale = |hz: f64| 1.5 - hz / 1000.0;
        let vibrato = || Swing {
            from: 0.0,
            cents: 40.0,
            rate: 5.5,
            delay: Micros::from_millis(200),
            fade_in: Micros::from_millis(182),
            tilt: 0.2,
        };
        let breath = |formants, step_formants| {
            Some(Breath::Formant(FormantBreath {
                level: 0.05,
                formants,
                pulse: 1.0,
                puff: 6.0,
                lowest: None,
                step_formants,
            }))
        };
        let harmonics: Vec<f64> = (1..=8).map(|n| 1.0 / f64::from(n)).collect();
        let phases: Vec<f64> = (1..=8).map(|n| 0.3 * f64::from(n)).collect();
        let plain = Tone::new(hz, rate, length, &PLAIN_HARMONICS);
        let tone = match name {
            "drift" => Tone {
                drift_cents: 4.0,
                jitter_cents: 12.0,
                ..plain
            },
            "onset" => Tone {
                flutter: 0.04,
                jitter_cents: 12.0,
                jitter_puff: 2.0,
                approach: Some(Approach {
                    cents: -25.0,
                    glide: Micros::from_millis(70),
                }),
                shimmer: 0.06,
                ..plain
            },
            "legato" => Tone {
                steps: &legato,
                flutter: 0.04,
                vibrato: Some(vibrato()),
                drift_cents: 4.0,
                ..plain
            },
            "vowels" => Tone {
                steps: &legato,
                vibrato: Some(vibrato()),
                jitter_cents: 12.0,
                breath: breath(&a, Some(&on_legato)),
                ..plain
            },
            "mixed" => Tone {
                steps: &gliding,
                vibrato: Some(vibrato()),
                drift_cents: 4.0,
                jitter_cents: 12.0,
                jitter_puff: 1.0,
                approach: Some(Approach {
                    cents: 30.0,
                    glide: Micros::from_millis(50),
                }),
                shimmer: 0.06,
                breath_at: Some(&breath_scale),
                unsteady_at: Some(&unsteady_scale),
                breath: breath(&a, Some(&on_gliding)),
                ..plain
            },
            "half" => {
                let render = render_rate(rate);
                let step = control_step(render);
                let points = samples_for(length, render) as usize / step + 2;
                let gains = (1..=8)
                    .map(|n| {
                        (0..points)
                            .map(|j| 1.0 / (1.0 + 0.01 * f64::from(n) * j as f64))
                            .collect()
                    })
                    .collect();
                Tone {
                    phases: Some(&phases),
                    envelopes: Some(Envelopes { step, gains }),
                    half_rate: true,
                    vibrato: Some(vibrato()),
                    drift_cents: 4.0,
                    jitter_cents: 12.0,
                    approach: Some(Approach {
                        cents: -20.0,
                        glide: Micros::from_millis(60),
                    }),
                    shimmer: 0.06,
                    breath: breath(&u, None),
                    attack: Micros::from_millis(60),
                    release: Micros::from_millis(100),
                    ..Tone::new(hz, rate, length, &harmonics)
                }
            }
            other => panic!("unknown case {other}"),
        };
        let mut out = Vec::new();
        synthesize_tone(&Tone { seed, ..tone }, &mut Vec::new(), &mut out);
        out
    }

    /// Tones that glide, drift, jitter and shimmer, with breath per step
    /// and at half the rate: bit for bit on the fixtures' platform,
    /// elsewhere the lines in full within 2^-20.
    #[test]
    fn moves_as_dart() {
        let (mut checked, mut misses) = (0, Vec::new());
        for line in fields(SYNTH).filter(|line| line[0] == "toned") {
            let kind = line[6];
            if !BIT_EXACT && kind != "full" {
                continue;
            }
            let rate = int(line[2]) as u32;
            let length = Micros(int(line[4]));
            let got = toned(line[1], rate, double(line[3]), length, int(line[5]));
            if let Some(miss) = sound_miss(&got, kind, &line[7..]) {
                misses.push(format!("{}: {miss}", line[1]));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 6 } else { 2 });
    }
}
