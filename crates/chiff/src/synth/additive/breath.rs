//! Breath: noise through formants, or in two bands that follow the tone.

use core::f64::consts::{PI, SQRT_2};

use super::{FAST_CONTROL_RATE, Section, Swing, control_step, smooth_noise, sway_at};
use super::{LN10_PER_20, PULSE_HIGH, PULSE_LOW, band_noise, held_points, of_unit_power};
use crate::math;
use crate::random::{Random, seed_for};
use crate::signal::{from_db, rms_of};
use crate::synth::filters::{butterworth, filter_in_place, one_pole_low_pass, resonator};
use crate::synth::formant::Formant;
use crate::synth::glide::{PitchStep, by_step_at};
use crate::synth::{rise, white_noise};
use crate::time::{Micros, samples_for};

/// Breath through `formants` in cascade, at `level` times the RMS of
/// the tone's harmonics. So it blends with the tone, it pulses with the
/// fundamental by `pulse`. It starts `puff` dB stronger, fading with a
/// time constant of 50 ms. Below `lowest` Hz, if given, it fades. With
/// `step_formants`, those of each step of a legato tone, if they differ,
/// it goes through those of the step sounding instead, crossfading over
/// the glides, through each set at the breath's level.
pub(crate) struct FormantBreath<'a> {
    pub(crate) level: f64,
    pub(crate) formants: &'a [Formant],
    pub(crate) pulse: f64,
    pub(crate) puff: f64,
    pub(crate) lowest: Option<f64>,
    pub(crate) step_formants: Option<&'a [Vec<Formant>]>,
}

/// Adds `breath` to `values`, a tone at `frequency` and `sample_rate`
/// measured over its first `measured` samples: white noise drawn from
/// `seed`, pulsing once per period, the period bent by `bend` as the
/// tone is, through the formants of the note of `steps` sounding,
/// scaled to the breath's level against the tone. Its level swings by a
/// factor of e ^ (tilt × sway) with `swing`'s sway and tilt, and is
/// scaled by `scale` at each sample, if given. With `until`, it is
/// added only to the first `until` samples, its level over `measured`
/// estimated from there, see [`steady_mean_square`].
#[allow(clippy::too_many_arguments)]
pub(super) fn add_formant_breath(
    values: &mut [f64],
    sample_rate: u32,
    frequency: f64,
    breath: &FormantBreath<'_>,
    measured: usize,
    bend: Option<&[f64]>,
    swing: Option<(&[f64], f64)>,
    scale: Option<&[f64]>,
    seed: i64,
    until: Option<usize>,
    steps: &[PitchStep],
) {
    let rate = f64::from(sample_rate);
    let length = until.map_or(values.len(), |until| values.len().min(until));
    let pulse = breath.pulse;
    let mut boost = from_db(breath.puff) - 1.0;
    let fading = math::exp(-1.0 / (0.05 * rate));
    let omega = 2.0 * PI * frequency / rate;
    let mut phase: f64 = 0.0;
    // parity: 4
    let mut random = Random::new(seed_for(2, seed));
    // parity: 63
    let noise: Vec<f64> = (0..length)
        .map(|i| {
            let white = random.next_double() * 2.0 - 1.0;
            let cycle = if pulse == 0.0 {
                0.0
            } else {
                0.5 - 0.5 * math::cos(phase)
            };
            phase += omega * (1.0 + bend.map_or(0.0, |bend| bend[i]));
            let swung = swing.map_or(1.0, |(sway, tilt)| math::exp(tilt * sway[i]));
            // parity: 7
            let value = white * (1.0 - pulse + pulse * cycle) * swung * (1.0 + boost);
            boost *= fading;
            value
        })
        .collect();
    let shaped = |mut noise: Vec<f64>, formants: &[Formant]| {
        let formants = formants
            .iter()
            .map(|formant| resonator(formant.hz, formant.bandwidth, sample_rate, None));
        let lowest = breath
            .lowest
            .map(|lowest| butterworth(lowest, sample_rate, true));
        let mut sections: Vec<Section> = formants.chain(lowest).map(Section::from).collect();
        for value in &mut noise {
            *value = sections
                .iter_mut()
                .fold(*value, |value, section| section.pass(value));
        }
        noise
    };
    let rms_over = |noise: &[f64]| {
        if length < measured {
            math::sqrt(steady_mean_square(noise, measured))
        } else {
            rms_of(noise, measured)
        }
    };
    let mut kinds: Vec<&[Formant]> = Vec::new();
    let kind_of: Vec<usize> = breath
        .step_formants
        .unwrap_or_default()
        .iter()
        .map(|formants| {
            kinds
                .iter()
                .position(|&kind| kind == formants.as_slice())
                .unwrap_or_else(|| {
                    kinds.push(formants);
                    kinds.len() - 1
                })
        })
        .collect();
    let (noise, noise_rms) = if steps.len() < 2 || kinds.len() < 2 {
        let noise = shaped(noise, breath.formants);
        let rms = rms_over(&noise);
        (noise, rms)
    } else {
        let step = control_step(sample_rate);
        let points = length / step + 2;
        let alone: Vec<Vec<f64>> = kind_of
            .iter()
            .map(|&k| {
                let mut share = vec![0.0; kinds.len()];
                share[k] = 1.0;
                share
            })
            .collect();
        let by_point: Vec<Vec<f64>> = (0..points)
            .map(|j| {
                by_step_at(&alone, steps, (j * step) as f64 / rate, |from, to, t| {
                    from.iter()
                        .zip(to)
                        .map(|(&from, &to)| from + (to - from) * t)
                        .collect()
                })
            })
            .collect();
        let shares: Vec<Vec<f64>> = (0..kinds.len())
            .map(|k| by_point.iter().map(|share| share[k]).collect())
            .collect();
        let mut mixed = vec![0.0; length];
        for (k, &formants) in kinds.iter().enumerate() {
            let mut part = shaped(noise.clone(), formants);
            let rms = rms_over(&part);
            if rms == 0.0 {
                continue;
            }
            ramp_in_place(&mut part, &shares[k], step);
            for (sum, &value) in mixed.iter_mut().zip(&part) {
                *sum += value / rms;
            }
        }
        (mixed, 1.0)
    };
    if noise_rms == 0.0 {
        return;
    }
    let gain = breath.level * rms_of(values, measured) / noise_rms;
    for (i, (value, &noise)) in values.iter_mut().zip(&noise).enumerate() {
        *value += gain * scale.map_or(1.0, |scale| scale[i]) * noise;
    }
}

/// The mean square of the first `measured` samples of `noise`, made only
/// as far as it is long: where made as it is, beyond as over its second
/// half, taken as steady.
fn steady_mean_square(noise: &[f64], measured: usize) -> f64 {
    let (made, half) = (noise.len(), noise.len() / 2);
    let (mut sum, mut late) = (0.0, 0.0);
    for (i, &value) in noise.iter().enumerate() {
        let square = value * value;
        sum += square;
        if i >= half {
            late += square;
        }
    }
    // parity: 7
    (sum + (measured - made) as f64 * late / (made - half) as f64) / measured as f64
}

/// Breath in two bands that follow the tone. The low band,
/// from `low_cut` to about 3 kHz, pulses with the fundamental by `pulse`.
/// The high band, `air` times as strong, from 4 to about 10 kHz, comes in
/// bursts: gated once per period by a von Mises bump of concentration
/// `gate_width`, peaking `gate_peak` radians after the fundamental's
/// positive peak, its first harmonic `gate` of its mean.
///
/// At `level` times the RMS of the tone's harmonics while the note is
/// held, its octave bands below 1 kHz, 1–2, 2–4, 4–8 and above 8 kHz
/// swell with a vibrato by `db_per_cent`; all wander alike at random from
/// 1.5 to 8 Hz by `wander` dB peak to peak, the high band slowly by up to
/// `colour` dB more. Quick changes of the tone's level carry over to it
/// while the note is held.
///
/// It rises over half the tone's attack, puffing `puff` dB stronger about
/// a fifth into it, the high band `high_puff` of that, and fades from
/// where the tone's release begins over `tail` longer than the tone,
/// which it makes as much longer. Its `onset`, if given, adds a burst
/// before the tone sounds.
pub(crate) struct GatedBreath {
    pub(crate) level: f64,
    pub(crate) low_cut: f64,
    pub(crate) pulse: f64,
    pub(crate) air: f64,
    pub(crate) gate: f64,
    pub(crate) gate_peak: f64,
    pub(crate) gate_width: f64,
    pub(crate) puff: f64,
    pub(crate) high_puff: f64,
    pub(crate) wander: f64,
    pub(crate) colour: f64,
    pub(crate) db_per_cent: Vec<f64>,
    pub(crate) tail: Micros,
    pub(crate) onset: Option<BreathOnset>,
}

/// A burst of breath from `low` to `high` Hz as a note starts: setting in
/// `lead` before the tone reaches a tenth of its level and filling the
/// breath up to its held level within 10 ms, then `peak` dB over it 20 ms
/// after that point for some 25 ms, it fills the breath's dips for 0.4 s
/// after that point.
pub(crate) struct BreathOnset {
    pub(crate) lead: Micros,
    pub(crate) peak: f64,
    pub(crate) low: f64,
    pub(crate) high: f64,
}

/// How long a [`BreathOnset`] takes to fill the breath and to leave it.
const ONSET_RAMP: Micros = Micros(10_000);

/// When a [`BreathOnset`] peaks after the tone reaches a tenth of its
/// level.
const ONSET_PEAK_AFTER: Micros = Micros(20_000);

/// How long a [`BreathOnset`] fills the breath after the tone reaches a
/// tenth of its level.
const ONSET_SPAN: Micros = Micros(400_000);

/// Entries of the gate tables over a period.
const GATE_SIZE: usize = 512;

/// How long the puff of a [`GatedBreath`] lasts, about, in seconds.
const PUFF_WIDTH: f64 = 0.025;

/// How long a [`GatedBreath`] takes to set in, so its puff starts without
/// a click.
const BREATH_ONSET: Micros = Micros(5000);

/// The noise of `breath` for `tone`, the harmonics of a note at
/// `frequency` with `attack` still to come, lasting `breath`'s tail
/// longer, not yet faded out (see [`ended_breath`]). Its levels are taken
/// over the first `measured` samples of `tone`. Its gate follows the
/// fundamental as bent by `bend` and its level `vibrato`, if given.
/// `tone_swell` gives the tone's power as its partials pulse, at control
/// points that many samples apart: the breath does not follow it. Drawn from
/// `seed`. With `until`, it is made only that long, with no tail, its levels
/// over `measured` estimated from there.
#[allow(clippy::too_many_arguments)]
pub(super) fn gated_breath(
    tone: &[f64],
    sample_rate: u32,
    frequency: f64,
    breath: &GatedBreath,
    measured: usize,
    attack: Micros,
    bend: Option<&[f64]>,
    vibrato: Option<&Swing>,
    tone_swell: Option<(&[f64], usize)>,
    seed: i64,
    until: Option<usize>,
) -> Vec<f64> {
    let rate = f64::from(sample_rate);
    let length = tone.len();
    let tail = samples_for(breath.tail, sample_rate) as usize;
    let n = length + tail;
    if length == 0 {
        return vec![0.0; n];
    }
    let made = until.map_or(n, |until| n.min(until));
    let below = |hz: f64| math::min(hz, 0.45 * rate);
    let step = (rate / FAST_CONTROL_RATE).round() as usize;
    let control_rate = (rate / step as f64).round() as u32;
    let points = n / step + 2;
    let mut follow = vec![1.0; points];
    let quick = math::exp(-1.0 / (0.03 * rate));
    let slow = math::exp(-1.0 / (0.3 * rate));
    let held_from = (0.4 * rate).round() as usize;
    let (mut fast, mut steady) = (0.0, 0.0);
    for (i, &value) in tone.iter().enumerate() {
        let x = match tone_swell {
            None => value * value,
            Some((power, every)) => value * value / power[(i / every).min(power.len() - 1)],
        };
        fast = quick * fast + (1.0 - quick) * x;
        steady = slow * steady + (1.0 - slow) * x;
        if i >= held_from && i % step == 0 && steady > 0.0 {
            follow[i / step] = math::sqrt(fast / steady).clamp(0.5, 2.0);
        }
    }
    let shade = smooth_noise(points, control_rate, seed.wrapping_add(3), 2.0);
    let low_level = follow;
    let high_level: Vec<f64> = (0..points)
        .map(|j| low_level[j] * breath.air * math::exp(breath.colour * shade[j] * LN10_PER_20))
        .collect();
    let swells = band_swells(
        breath,
        vibrato,
        points,
        (measured + tail) / step + 2,
        control_rate,
        held_points(measured, sample_rate, step),
        seed.wrapping_add(1),
    );
    let low_cut = breath.low_cut;
    let bands = Bands {
        gate: Gate {
            frequency,
            sample_rate,
            bend: bend.map(|bend| &bend[..length]),
            tables: gate_tables(breath),
        },
        low: [
            butterworth(low_cut, sample_rate, true),
            butterworth(low_cut, sample_rate, true),
            butterworth(0.8 * low_cut, sample_rate, true),
            butterworth(below(2500.0), sample_rate, false),
            butterworth(below(4000.0), sample_rate, false),
        ]
        .map(Section::from),
        high: [
            butterworth(below(4000.0), sample_rate, true),
            one_pole_low_pass(below(10_000.0), sample_rate),
        ]
        .map(Section::from),
        low_edges: [below(2000.0), below(1000.0)]
            .map(|edge| butterworth(edge, sample_rate, true).into()),
        high_edge: butterworth(below(8000.0), sample_rate, true).into(),
    };
    let (mut swung_low, mut swung_high) =
        bands.render(made, seed, &swells, [&low_level, &high_level], step);
    let mut sum = 0.0;
    if made < measured {
        sum = estimated_power(&swung_low, &swells[..3], &low_level, measured, step)
            + estimated_power(&swung_high, &swells[3..], &high_level, measured, step);
    } else {
        for i in 0..measured {
            sum += (swung_low[i] + swung_high[i]) * (swung_low[i] + swung_high[i]);
        }
    }
    let mut out = vec![0.0; made];
    if sum == 0.0 {
        return out;
    }
    let tone_rms = rms_of(tone, measured);
    let gain = breath.level * tone_rms / math::sqrt(sum / measured as f64);

    let seconds = attack.0 as f64 / 1e6;
    let (rising, puff_at) = (0.5 * seconds, 0.2 * seconds);
    let rise_to = |t: f64, span: f64| {
        if span <= 0.0 {
            1.0
        } else {
            rise((t / span).clamp(0.0, 1.0))
        }
    };
    let puff_top = from_db(breath.puff) - rise_to(puff_at, rising);
    let onset = samples_for(BREATH_ONSET, sample_rate) as usize;
    let fade_at = |i: usize| {
        if i < onset {
            rise(i as f64 / onset as f64)
        } else {
            1.0
        }
    };
    let mut low_fade = vec![0.0; points];
    let mut high_fade = vec![0.0; points];
    for j in 0..points {
        let t = j as f64 / f64::from(control_rate);
        let up = rise_to(t, rising);
        let away = (t - puff_at) / PUFF_WIDTH;
        let puff = puff_top * math::exp(-away * away);
        let fade = fade_at(j * step);
        low_fade[j] = gain * fade * (up + puff);
        high_fade[j] = gain * fade * (up + breath.high_puff * puff);
    }
    ramp_in_place(&mut swung_low, &low_fade, step);
    ramp_in_place(&mut swung_high, &high_fade, step);
    for (i, value) in out.iter_mut().enumerate() {
        *value = swung_low[i] + swung_high[i];
    }
    if let Some(burst) = &breath.onset {
        add_onset(
            &mut out,
            tone,
            sample_rate,
            burst,
            attack,
            breath.level * tone_rms,
            tone_rms,
            &fade_at,
            seed.wrapping_add(6),
        );
    }
    out
}

/// The phase of a fundamental at `frequency`, bent by `bend` at each
/// sample of the tone and held at its last beyond, and the pulse and gate
/// of [`gate_tables`] there.
struct Gate<'a> {
    frequency: f64,
    sample_rate: u32,
    bend: Option<&'a [f64]>,
    tables: (Vec<f64>, Vec<f64>),
}

/// The two bands of a [`GatedBreath`]'s noise: white noise gated by
/// `gate`, through the filters of `low` and `high` in turn, split at
/// `low_edges`, from the highest, and at `high_edge`: each part the part
/// above its lower edge less the parts above, so they add up to the band.
struct Bands<'a> {
    gate: Gate<'a>,
    low: [Section; 5],
    high: [Section; 2],
    low_edges: [Section; 2],
    high_edge: Section,
}

impl Bands<'_> {
    /// The first `made` samples of the low and the high band, drawn from
    /// `seed`: the parts of each, from the lowest, times `swells` and added
    /// up, the band times its `levels`, each one gain per `step` samples,
    /// linearly interpolated in between.
    ///
    /// Each filter takes its sample one step after the filter before it,
    /// so that all of them work at once.
    fn render(
        mut self,
        made: usize,
        seed: i64,
        swells: &[Vec<f64>],
        levels: [&[f64]; 2],
        step: usize,
    ) -> (Vec<f64>, Vec<f64>) {
        // parity: 3
        let mut low_noise = Random::new(seed.wrapping_add(4));
        let mut high_noise = Random::new(seed.wrapping_add(5));
        let Gate {
            frequency,
            sample_rate,
            bend,
            tables: (pulsed, gated),
        } = &self.gate;
        let turn = 2.0 * PI;
        let omega = turn * frequency / f64::from(*sample_rate);
        let mut phase = 0.0;
        let mut low_band = vec![0.0; made];
        let mut high_band = vec![0.0; made];
        let mut ramps: Vec<Ramp> = swells.iter().map(|gains| Ramp::new(gains, step)).collect();
        let (low_swells, high_swells) = ramps.split_at_mut(3);
        let [mut low_level, mut high_level] = levels.map(|gains| Ramp::new(gains, step));
        let low_stages = self.low.len();
        let high_stages = self.high.len();
        let mut low = [0.0; 5];
        let mut high = [0.0; 2];
        let (mut rest, mut top) = (0.0, 0.0);
        let runs = |stage: usize, t: usize| stage <= t && t < made + stage;
        for t in 0..made + low_stages + 1 {
            if runs(low_stages + 1, t) {
                let middle = self.low_edges[1].pass(rest);
                let parts = [rest - middle, middle, top];
                let mut swung = 0.0;
                for (part, swell) in parts.into_iter().zip(low_swells.iter_mut()) {
                    swung += part * swell.next();
                }
                low_band[t - low_stages - 1] = swung * low_level.next();
            }
            if runs(low_stages, t) {
                let band = low[low_stages - 1];
                top = self.low_edges[0].pass(band);
                rest = band - top;
            }
            for k in (1..low_stages).rev() {
                if runs(k, t) {
                    low[k] = self.low[k].pass(low[k - 1]);
                }
            }
            if runs(high_stages, t) {
                let band = high[high_stages - 1];
                let air = self.high_edge.pass(band);
                let mut swung = 0.0;
                for (part, swell) in [band - air, air].into_iter().zip(high_swells.iter_mut()) {
                    swung += part * swell.next();
                }
                high_band[t - high_stages] = swung * high_level.next();
            }
            for k in (1..high_stages).rev() {
                if runs(k, t) {
                    high[k] = self.high[k].pass(high[k - 1]);
                }
            }
            if t < made {
                let at = (phase + PI) / turn * GATE_SIZE as f64;
                let k = (at.floor() as usize).min(GATE_SIZE - 1);
                let within = at - k as f64;
                let white_low = low_noise.next_double() * 2.0 - 1.0;
                let white_high = high_noise.next_double() * 2.0 - 1.0;
                let gated_low = white_low * (pulsed[k] + (pulsed[k + 1] - pulsed[k]) * within);
                let gated_high = white_high * (gated[k] + (gated[k + 1] - gated[k]) * within);
                phase += match bend {
                    None => omega,
                    Some(bend) => omega * (1.0 + bend[t.min(bend.len() - 1)]),
                };
                if phase > PI {
                    phase -= turn;
                }
                low[0] = self.low[0].pass(gated_low);
                high[0] = self.high[0].pass(gated_high);
            }
        }
        (low_band, high_band)
    }
}

/// Gains one per `step` samples, linearly interpolated in between as
/// [`ramp_in_place`] steps them, one sample after another.
struct Ramp<'a> {
    gains: &'a [f64],
    step: usize,
    next_point: usize,
    left: usize,
    gain: f64,
    slope: f64,
}

impl Ramp<'_> {
    fn new(gains: &[f64], step: usize) -> Ramp<'_> {
        Ramp {
            gains,
            step,
            next_point: 0,
            left: 0,
            gain: 0.0,
            slope: 0.0,
        }
    }

    /// The gain at the next sample.
    fn next(&mut self) -> f64 {
        if self.left == 0 {
            let j = self.next_point;
            self.gain = self.gains[j];
            self.slope = (self.gains[j + 1] - self.gains[j]) / self.step as f64;
            self.next_point += 1;
            self.left = self.step;
        }
        let gain = self.gain;
        self.gain += self.slope;
        self.left -= 1;
        gain
    }
}

/// The sum of the squares of the first `measured` samples of `band`,
/// noise made only as far as it is long, swung by `swells` and scaled by
/// `level` at control points `step` samples apart: its sum where made,
/// times how much more the square of `level` times the mean of `swells`
/// adds up to over `measured` than there.
fn estimated_power(
    band: &[f64],
    swells: &[Vec<f64>],
    level: &[f64],
    measured: usize,
    step: usize,
) -> f64 {
    let made = band.len() as i64;
    let mut sum = 0.0;
    for &value in band {
        sum += value * value;
    }
    let (measured, step) = (measured as i64, step as i64);
    let (mut whole, mut there) = (0.0, 0.0);
    let mut j = 0;
    while j * step < measured {
        let mut swell = 0.0;
        for gains in swells {
            swell += gains[j as usize];
        }
        let weight = level[j as usize] * swell / swells.len() as f64;
        let power = weight * weight;
        whole += power * (measured.min((j + 1) * step) - j * step) as f64;
        there += power * (made.min((j + 1) * step) - j * step).max(0) as f64;
        j += 1;
    }
    if there == 0.0 {
        0.0
    } else {
        sum * whole / there
    }
}

/// Gains of the five octave bands of `breath` at `points` control points
/// at `control_rate`: each swelling with `vibrato` by its dB per cent,
/// all wandering alike, drawn from `seed` as loud over the first
/// `measured` points as anywhere, each at a mean power of 1 over the
/// points of `held`.
fn band_swells(
    breath: &GatedBreath,
    vibrato: Option<&Swing>,
    points: usize,
    measured: usize,
    control_rate: u32,
    held: (usize, usize),
    seed: i64,
) -> Vec<Vec<f64>> {
    let spread = breath.wander / (2.0 * SQRT_2);
    let random = (spread != 0.0)
        .then(|| band_noise(points, control_rate, seed, PULSE_LOW, PULSE_HIGH, measured));
    let cents = vibrato.map_or(0.0, |vibrato| vibrato.cents);
    // parity: 45
    let swing: Vec<f64> = (0..points)
        .map(|j| match vibrato {
            Some(vibrato) if cents != 0.0 => {
                cents * sway_at(vibrato, j as f64 / f64::from(control_rate))
            }
            _ => 0.0,
        })
        .collect();
    let swells = &breath.db_per_cent;
    (0..5)
        .map(|b| {
            let mut gains: Vec<f64> = (0..points)
                .map(|j| {
                    // parity: 7
                    let db = if swells.is_empty() {
                        0.0
                    } else {
                        swells[b.min(swells.len() - 1)] * swing[j]
                            + spread * random.as_ref().map_or(0.0, |r| r[j])
                    };
                    math::exp(db * LN10_PER_20)
                })
                .collect();
            of_unit_power(&mut gains, held);
            gains
        })
        .collect()
}

/// Adds the `burst` to `breath`, held at `held`, for `tone` with
/// `attack` still to come, whose harmonics have an RMS of `tone_rms`:
/// noise in its band filling the breath, as measured in 10 ms blocks, up
/// to the level it asks for, faded as the breath is by `fade_at`. Drawn
/// from `seed`.
#[allow(clippy::too_many_arguments)]
fn add_onset(
    breath: &mut [f64],
    tone: &[f64],
    sample_rate: u32,
    burst: &BreathOnset,
    attack: Micros,
    held: f64,
    tone_rms: f64,
    fade_at: &dyn Fn(usize) -> f64,
    seed: i64,
) {
    let rate = f64::from(sample_rate);
    let (length, n) = (tone.len(), breath.len());
    let block = (0.01 * rate).round() as usize;
    let attack_length = (samples_for(attack, sample_rate) as usize).min(length / 2);
    let mut reached = None;
    let mut k = 0;
    while (k + 1) * block <= length && reached.is_none() {
        let mut sum = 0.0;
        for (i, &value) in tone
            .iter()
            .enumerate()
            .take((k + 1) * block)
            .skip(k * block)
        {
            let x = value
                * (if i < attack_length {
                    rise(i as f64 / attack_length as f64)
                } else {
                    1.0
                });
            sum += x * x;
        }
        if sum / block as f64 >= 0.01 * tone_rms * tone_rms {
            reached = Some(k * block);
        }
        k += 1;
    }
    let Some(reached) = reached else { return };
    let from = reached as i64 - samples_for(burst.lead, sample_rate);
    let start = from.max(0) as usize;
    let until = n.min(reached + samples_for(ONSET_SPAN, sample_rate) as usize);
    if until <= start {
        return;
    }
    let blocks = until.div_ceil(block);
    let envelope: Vec<f64> = (0..blocks)
        .map(|k| {
            let to = ((k + 1) * block).min(n);
            let mut sum = 0.0;
            for &value in &breath[k * block..to] {
                sum += value * value;
            }
            math::sqrt(sum / (to - k * block) as f64)
        })
        .collect();
    // parity: 3
    let mut noise = white_noise(until - start, seed);
    for filter in [
        butterworth(burst.low, sample_rate, true),
        butterworth(math::min(burst.high, 0.45 * rate), sample_rate, false),
    ] {
        filter_in_place(filter, &mut noise);
    }
    let noise_rms = rms_of(&noise, noise.len());
    if noise_rms == 0.0 {
        return;
    }
    let ramp = samples_for(ONSET_RAMP, sample_rate) as f64;
    let peak_at = (reached as i64 + samples_for(ONSET_PEAK_AFTER, sample_rate)) as f64;
    let width = PUFF_WIDTH * rate;
    let top = from_db(burst.peak) - 1.0;
    for i in start..until {
        let up = ((i as i64 - from) as f64 / ramp).clamp(0.0, 1.0);
        let down = ((until - i) as f64 / ramp).clamp(0.0, 1.0);
        let away = (i as f64 - peak_at) / width;
        let target = held * up * down * (1.0 + top * math::exp(-away * away));
        let at = i as f64 / block as f64;
        let k = (at.floor() as usize).min(blocks - 1);
        let next = (k + 1).min(blocks - 1);
        let measured = envelope[k] + (envelope[next] - envelope[k]) * (at - k as f64);
        let need = target * target * fade_at(i) * fade_at(i) - measured * measured;
        if need > 0.0 {
            breath[i] += noise[i - start] / noise_rms * math::sqrt(need);
        }
    }
}

/// The low band's pulse and the high band's gate of `breath` at
/// [`GATE_SIZE`] + 1 phases of the fundamental from −π to π.
fn gate_tables(breath: &GatedBreath) -> (Vec<f64>, Vec<f64>) {
    let (width, pulse) = (breath.gate_width, breath.pulse);
    let mean = bessel_i(0, width);
    let depth = breath.gate * mean / (2.0 * bessel_i(1, width));
    let peak_at = PI / 2.0 + breath.gate_peak;
    let phases = (0..=GATE_SIZE).map(|k| -PI + 2.0 * PI * k as f64 / GATE_SIZE as f64);
    let pulsed = phases
        .clone()
        .map(|phase| 1.0 - pulse + pulse * (0.5 - 0.5 * math::cos(phase)))
        .collect();
    let gated = phases
        .map(|phase| 1.0 + depth * (math::exp(width * math::cos(phase - peak_at)) / mean - 1.0))
        .collect();
    (pulsed, gated)
}

/// Multiplies `values` by `gains`, one per `step` samples, linearly
/// interpolated in between.
fn ramp_in_place(values: &mut [f64], gains: &[f64], step: usize) {
    let (mut from, mut j) = (0, 0);
    while from < values.len() {
        let to = (from + step).min(values.len());
        let slope = (gains[j + 1] - gains[j]) / step as f64;
        let mut gain = gains[j];
        for value in &mut values[from..to] {
            *value *= gain;
            gain += slope;
        }
        from += step;
        j += 1;
    }
}

/// The modified Bessel function of the first kind of `order` at `x`.
fn bessel_i(order: u32, x: f64) -> f64 {
    let mut term = math::pow(x / 2.0, f64::from(order));
    for k in 1..=order {
        term /= f64::from(k);
    }
    let mut sum = 0.0;
    for k in 0..40u32 {
        sum += term;
        term *= (x / 2.0) * (x / 2.0) / f64::from((k + 1) * (k + 1 + order));
    }
    sum
}

/// The first `at` samples of `breath`, rendered on past the end of its
/// tone, and the `tail` after them, fading out from where the tone's
/// `release` begins to the end of the tail.
pub(super) fn ended_breath(
    breath: &[f64],
    at: usize,
    tail: usize,
    release: Micros,
    sample_rate: u32,
) -> Vec<f64> {
    let n = at + tail;
    let mut out = breath[..n].to_vec();
    let fading = (samples_for(release, sample_rate) as usize).min(at / 2);
    let from = at - fading;
    for (i, value) in out.iter_mut().enumerate().skip(from) {
        *value *= 1.0 - rise((i - from) as f64 / (n - from) as f64);
    }
    out
}
