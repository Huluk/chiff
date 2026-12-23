//! Plucked strings: a fingertip's pluck and a pick's.

use core::f64::consts::PI;

use super::additive::finish_tone;
use super::curve::{Curve, curve_at};
use super::filters::{butterworth, filter_in_place};
use super::modal_string::{Body, ModalString, Modes, keeps_first_partial, retune};
use super::{double_rate, render_rate, rise, white_noise};
use crate::math;
use crate::random::{seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::time::{Micros, samples_for};

/// A fingertip pulls the string aside for `touch` and lets it slip off
/// over `release`; its touch rustles, rising until the string slips off,
/// at its loudest `touch_level` dB below the string. `gain` is a factor
/// on the force with which the string is set going.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FingerPluck {
    pub(crate) touch: Micros,
    pub(crate) release: Micros,
    pub(crate) touch_level: f64,
    pub(crate) gain: f64,
}

/// A pick catches the string and snaps off it over `release`: narrower
/// than a fingertip, so more of the high partials sound, softened above
/// `corner` Hz by `softening` dB per octave instead of the strings' own
/// softening and treble losses, and with a tick as it lets go, at its
/// loudest `tick` dB above the force of the string on the bridge. `gain`
/// is a factor on the force with which the string is set going.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PickPluck {
    pub(crate) release: Micros,
    pub(crate) corner: f64,
    pub(crate) softening: f64,
    pub(crate) tick: f64,
    pub(crate) gain: f64,
}

/// How a plucked string is set going.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Excitation {
    Finger(FingerPluck),
    Pick(PickPluck),
}

impl From<FingerPluck> for Excitation {
    fn from(finger: FingerPluck) -> Excitation {
        Excitation::Finger(finger)
    }
}

impl Excitation {
    /// The factor on the force with which the string is set going.
    fn gain(&self) -> f64 {
        match self {
            Excitation::Finger(finger) => finger.gain,
            Excitation::Pick(pick) => pick.gain,
        }
    }

    /// This excitation as played with `emphasis`, from −1 to 1: the string
    /// slips off quicker the larger it is, and a pick ticks louder. At 0 as
    /// it is, to the bit.
    fn emphasised(self, emphasis: f64) -> Excitation {
        if emphasis == 0.0 {
            return self;
        }
        let release = |time: Micros| time.times(math::pow(2.0, -QUICKER * emphasis));
        match self {
            Excitation::Finger(finger) => Excitation::Finger(FingerPluck {
                release: release(finger.release),
                ..finger
            }),
            Excitation::Pick(pick) => Excitation::Pick(PickPluck {
                release: release(pick.release),
                tick: pick.tick + TICKS * emphasis,
                ..pick
            }),
        }
    }
}

/// One string of a plucked tone: sounding at `frequency`, set going at
/// `start` by `excitation`, a fingertip's pluck unless said otherwise,
/// played with `emphasis` ([`Excitation::emphasised`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PluckedNote<E = FingerPluck> {
    pub(crate) frequency: f64,
    pub(crate) start: Micros,
    pub(crate) excitation: E,
    pub(crate) emphasis: f64,
}

/// By how many octaves the partials of a string are softened later at
/// emphasis 1, and earlier at −1: a string pulled further snaps off a firmer
/// finger or pick. A guess, not fitted: no recordings of one string plucked
/// at several strengths were measured.
const BRIGHTER: f64 = 1.0;

/// By how many octaves a string slips off quicker at emphasis 1, and slower
/// at −1. A guess, as [`BRIGHTER`].
const QUICKER: f64 = 1.0;

/// How many dB louder a pick's tick is against the string at emphasis 1,
/// and softer at −1. A guess, as [`BRIGHTER`].
const TICKS: f64 = 3.0;

/// What a family of plucked strings brings to [`synthesize_plucked`], each
/// by note: how long the fundamental rings (`decays`, in s to 1/e), the
/// loss per s towards which higher partials decay (`upper_losses`,
/// partial n getting there by 1 − e^(−(n − 1) / `loss_ramp`)), the
/// multiple of the fundamental above which a fingertip softens the
/// partials (`corners`, by `softening` dB per octave), the strike point
/// as a share of the string (`strikes`, spread from 1 − `spread_width`
/// to 1 + `spread_width` times it) and the inharmonicity (`stiffness`);
/// and where the body radiates, from `body_lowest` to `body_highest` Hz.
/// Partials above `treble_from` Hz lose `treble_losses` per s more per
/// kHz above it. On a string whose fundamental is at most `scatter` Hz,
/// the partials above it reach the bridge spread over a period, see
/// [`Dispersion`]; a string above it is not spread.
pub(crate) struct PluckedModel {
    pub(crate) decays: &'static Curve,
    pub(crate) upper_losses: &'static Curve,
    pub(crate) corners: &'static Curve,
    pub(crate) strikes: &'static Curve,
    pub(crate) stiffness: &'static Curve,
    pub(crate) body_lowest: f64,
    pub(crate) body_highest: f64,
    pub(crate) loss_ramp: f64,
    pub(crate) spread_width: f64,
    pub(crate) scatter: f64,
    pub(crate) treble_losses: &'static Curve,
    pub(crate) treble_from: f64,
    pub(crate) softening: f64,
}

/// The fade at the end of every plucked tone.
const RELEASE: Micros = Micros(80_000);

/// The peak a plucked tone is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// Appends a tone of plucked `strings` of `model`, `duration` long at
/// `sample_rate`, to `out`: each string set going by its excitation, all
/// driving one body without resonances of its own, rendered at
/// [`render_rate`], faded out over [`RELEASE`] and normalised to
/// [`PEAK`]. The strings are lowered as tuners do, see [`retune`].
/// Rendered at half of `sample_rate`, the tone has an even number of
/// samples: one fewer than `duration` holds where that number is odd.
pub(crate) fn synthesize_plucked<E: Copy + Into<Excitation>>(
    strings: &[PluckedNote<E>],
    sample_rate: u32,
    model: &PluckedModel,
    duration: Micros,
    out: &mut Vec<f32>,
) {
    synthesize_plucked_seeded(strings, sample_rate, model, duration, 0, out);
}

/// [`synthesize_plucked`], the noise of each fingertip's rustle and
/// pick's tick drawn for `seed` and the string's pitch; seed 0 draws as
/// [`synthesize_plucked`] does.
pub(crate) fn synthesize_plucked_seeded<E: Copy + Into<Excitation>>(
    strings: &[PluckedNote<E>],
    sample_rate: u32,
    model: &PluckedModel,
    duration: Micros,
    seed: u64,
    out: &mut Vec<f32>,
) {
    let rate = render_rate(sample_rate);
    let body = Body::new(rate, model.body_lowest, model.body_highest);
    let mut bridge = vec![0.0; samples_for(duration, rate) as usize];
    for string in strings {
        // parity: 4
        let noise_seed = seed_for(seed_of(string.frequency), seed as i64);
        let excitation = string.excitation.into().emphasised(string.emphasis);
        let modes = |brightness: f64| {
            tuned_modes(
                string.frequency,
                rate,
                &body,
                model,
                &excitation,
                brightness,
            )
        };
        let (modes, gain) = if string.emphasis == 0.0 {
            (modes(1.0), excitation.gain())
        } else {
            // As loud as without emphasis, so that a chord keeps its balance.
            let (plain, played) = (
                modes(1.0),
                modes(math::pow(2.0, BRIGHTER * string.emphasis)),
            );
            let level = radiated(&plain, &body) / radiated(&played, &body);
            (played, excitation.gain() * level)
        };
        let dispersion = Dispersion::over(rate, model.scatter, 1.0 / string.frequency);
        let start = samples_for(string.start, rate) as usize;
        match excitation {
            Excitation::Finger(finger) => {
                let slip = start + samples_for(finger.touch, rate) as usize;
                ring(
                    &modes,
                    slip,
                    &mut bridge,
                    samples_for(finger.release, rate) as usize,
                    gain,
                    &dispersion,
                );
                rustle(
                    &mut bridge,
                    start,
                    slip,
                    rate,
                    gain * from_db(-finger.touch_level) * swing(&modes),
                    noise_seed,
                );
            }
            Excitation::Pick(pick) => {
                ring(
                    &modes,
                    start,
                    &mut bridge,
                    samples_for(pick.release, rate) as usize,
                    gain,
                    &dispersion,
                );
                tick(
                    &mut bridge,
                    start,
                    rate,
                    gain * from_db(pick.tick) * swing(&modes),
                    noise_seed,
                );
            }
        }
    }
    body.radiate(&mut bridge);
    // parity: 12
    let mut sound = if rate == sample_rate {
        bridge
    } else {
        double_rate(&bridge)
    };
    finish_tone(&mut sound, sample_rate, RELEASE, PEAK, out);
}

/// Whether a string of `model` at `frequency` keeps a partial at
/// `sample_rate`, as [`tuned_modes`] counts them before it lowers the
/// string.
pub(crate) fn keeps_a_partial(frequency: f64, sample_rate: u32, model: &PluckedModel) -> bool {
    let inharmonicity = curve_at(model.stiffness, frequency);
    keeps_first_partial(frequency, inharmonicity, render_rate(sample_rate))
}

/// Partials of a string of `model` at `frequency` at `rate`, set going
/// by `excitation`, softened from `brightness` times as high on, lowered
/// until it sounds at `frequency` through `body`.
fn tuned_modes(
    frequency: f64,
    rate: u32,
    body: &Body,
    model: &PluckedModel,
    excitation: &Excitation,
    brightness: f64,
) -> Modes {
    let (min_corner, softening, treble) = match excitation {
        Excitation::Finger(_) => (
            0.0,
            model.softening,
            curve_at(model.treble_losses, frequency),
        ),
        Excitation::Pick(pick) => (pick.corner, pick.softening, 0.0),
    };
    let decay = curve_at(model.decays, frequency);
    let extra = math::max(0.0, curve_at(model.upper_losses, frequency) - 1.0 / decay);
    let ramp = model.loss_ramp;
    // parity: 7
    let damping = |f: f64| {
        (extra + treble * math::max(0.0, f - model.treble_from) / 1000.0)
            * (1.0 - math::exp(-(f / frequency - 1.0) / ramp))
    };
    let string = |cents: f64| ModalString {
        frequency: frequency * math::pow(2.0, cents / 1200.0),
        length: 0.65,
        inharmonicity: curve_at(model.stiffness, frequency),
        strike: curve_at(model.strikes, frequency),
        decay,
        damping: &damping,
        corner: brightness * math::max(min_corner, frequency * curve_at(model.corners, frequency)),
        softening,
        spread: Some(model.spread_width),
    };
    let tuning = retune(&[string(0.0).modes(rate, 120)], |hz| body.gain_at(hz), rate);
    string(tuning).modes(rate, 120)
}

/// Force on the bridge with which the partials of `modes` swing, root
/// mean square, as a string held aside by a force of 1 is let go.
fn swing(modes: &Modes) -> f64 {
    let mut sum = 0.0;
    for k in 0..modes.len() {
        sum += math::pow(modes.held(k), 2.0);
    }
    math::sqrt(sum / 2.0)
}

/// Level at which `body` radiates the partials of `modes`, root mean
/// square, as a string held aside by a force of 1 is let go.
fn radiated(modes: &Modes, body: &Body) -> f64 {
    let mut sum = 0.0;
    for k in 0..modes.len() {
        sum += math::pow(modes.held(k) * body.gain_at(modes.hz[k]), 2.0);
    }
    math::sqrt(sum / 2.0)
}

/// Adds the rustle of a fingertip on the string from sample `from` to
/// `to`: noise from 200 Hz to 1.2 kHz, rising to `level` root mean
/// square and stopping within 1 ms as the string slips off.
fn rustle(bridge: &mut [f64], from: usize, to: usize, rate: u32, level: f64, seed: i64) {
    let end = to.min(bridge.len());
    if end <= from {
        return;
    }
    let length = end - from;
    let mut noise = white_noise(length, seed);
    filter_in_place(butterworth(200.0, rate, true), &mut noise);
    for _ in 0..2 {
        filter_in_place(butterworth(1200.0, rate, false), &mut noise);
    }
    let gain = level / rms_of(&noise, length);
    let stop = f64::from(rate / 1000);
    let whole = length as f64;
    for (i, &value) in noise.iter().enumerate() {
        let rise = math::pow(i as f64 / whole, 2.0);
        let end = math::min(1.0, (length - i) as f64 / stop);
        bridge[from + i] += gain * value * rise * end;
    }
}

/// Adds the tick of a pick letting go of a string at sample `at`: noise
/// above 2 kHz at `level` root mean square, fading within 3 ms.
fn tick(bridge: &mut [f64], at: usize, rate: u32, level: f64, seed: i64) {
    let length = (3 * rate as usize / 1000).min(bridge.len().saturating_sub(at));
    if length == 0 {
        return;
    }
    let mut noise = white_noise(length, seed);
    filter_in_place(butterworth(2000.0, rate, true), &mut noise);
    let gain = level / rms_of(&noise, length);
    let whole = length as f64;
    for (i, &value) in noise.iter().enumerate() {
        bridge[at + i] += gain * value * math::pow(1.0 - i as f64 / whole, 2.0);
    }
}

/// Adds to `bridge` the force of `modes` let go at sample `start`,
/// swelling in over `fade_in` samples as the string slips off. The force
/// that held the string aside goes with it, so the partials swing around
/// zero. If some partials are at most the dispersion's `from` and some
/// above it, those above pass `dispersion`; otherwise none do.
fn ring(
    modes: &Modes,
    start: usize,
    bridge: &mut [f64],
    fade_in: usize,
    gain: f64,
    dispersion: &Dispersion,
) {
    if bridge.len() <= start {
        return;
    }
    let length = bridge.len() - start;
    let split = modes.hz.iter().position(|&hz| hz > dispersion.from);
    let groups = match split {
        Some(split) if split > 0 => {
            let (low, high) = modes.split_at(split);
            vec![low, high]
        }
        _ => vec![modes.clone()],
    };
    let force = vec![1.0; length];
    let mut out = vec![0.0; length];
    for (i, group) in groups.iter().enumerate() {
        out.fill(0.0);
        group.ring(&force, &mut out);
        let mut held = 0.0;
        for k in 0..group.len() {
            held += group.held(k);
        }
        for value in out.iter_mut() {
            *value -= held;
        }
        if i == 1 {
            dispersion.apply(&mut out);
        }
        for (j, &value) in out.iter().enumerate() {
            let swell = if j < fade_in {
                rise(j as f64 / fade_in as f64)
            } else {
                1.0
            };
            bridge[start + j] += gain * value * swell;
        }
    }
}

/// A chain of `sections` first-order all-pass filters with coefficient
/// `a`: it passes every frequency at full strength, but delays the low
/// ones longer than the high ones, as a stiff string lets its high
/// partials run ahead. Plucked in phase, the partials from `from` Hz on
/// met the bridge as one click per period, which recorded strings spread
/// out.
struct Dispersion {
    a: f64,
    sections: u32,
    from: f64,
}

impl Dispersion {
    /// Delays the partials at `from` Hz about one `period` longer than
    /// those at four times that, with as few sections as that takes at
    /// `rate`.
    // parity: 7
    fn over(rate: u32, from: f64, period: f64) -> Dispersion {
        let low = 2.0 * PI * from / f64::from(rate);
        let high = 4.0 * low;
        let spread = |a: f64| delay(a, low) - delay(a, high);
        let mut widest = -0.5;
        let mut a = -0.5;
        while a > -0.995 {
            if spread(a) > spread(widest) {
                widest = a;
            }
            a -= 0.005;
        }
        let target = period * f64::from(rate);
        let sections = (target / spread(widest)).ceil().max(1.0) as u32;
        let (mut lo, mut hi) = (widest, 0.0);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.0;
            if f64::from(sections) * spread(mid) > target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Dispersion {
            a: (lo + hi) / 2.0,
            sections,
            from,
        }
    }

    fn apply(&self, x: &mut [f64]) {
        let mut left = self.sections;
        while left > 0 {
            let fused = if left >= 8 { 8 } else { left.min(4) };
            match fused {
                8 => all_pass_sections::<8>(self.a, x),
                4 => all_pass_sections::<4>(self.a, x),
                3 => all_pass_sections::<3>(self.a, x),
                2 => all_pass_sections::<2>(self.a, x),
                _ => all_pass_sections::<1>(self.a, x),
            }
            left -= fused;
        }
    }
}

/// `S` first-order all-pass sections of coefficient `a` in one pass
/// over `x`, each sample through them in turn, as a pass per section
/// would.
fn all_pass_sections<const S: usize>(a: f64, x: &mut [f64]) {
    let (mut before, mut out) = ([0.0; S], [0.0; S]);
    for value in x.iter_mut() {
        let mut v = *value;
        for s in 0..S {
            out[s] = a * v + before[s] - a * out[s];
            before[s] = v;
            v = out[s];
        }
        *value = v;
    }
}

/// Group delay in samples of one all-pass section with coefficient `a` at
/// `omega`.
fn delay(a: f64, omega: f64) -> f64 {
    (1.0 - a * a) / (1.0 + 2.0 * a * math::cos(omega) + a * a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disperses_by_a_period() {
        let rate = 22_050;
        let dispersion = Dispersion::over(rate, 250.0, 1.0 / 110.0);
        let low = 2.0 * PI * 250.0 / f64::from(rate);
        let spread = delay(dispersion.a, low) - delay(dispersion.a, 4.0 * low);
        let target = f64::from(rate) / 110.0;
        assert!(dispersion.sections >= 1);
        assert!((f64::from(dispersion.sections) * spread - target).abs() < 1e-6 * target);
    }

    #[test]
    fn batches_as_one_section_at_a_time() {
        use super::super::filters::filter_all_in_place;
        let input: Vec<f64> = (0..64).map(|i| math::sin(f64::from(i) * 0.7)).collect();
        let bits = |x: &[f64]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        for n in 1..=9 {
            let filters: Vec<_> = (1..=n)
                .map(|k| butterworth(f64::from(k) * 900.0, 22_050, k % 2 == 0))
                .collect();
            let (mut batched, mut single) = (input.clone(), input.clone());
            filter_all_in_place(&filters, &mut batched);
            for &filter in &filters {
                filter_in_place(filter, &mut single);
            }
            assert_eq!(bits(&batched), bits(&single), "{n} filters");
            let dispersion = Dispersion {
                a: -0.6,
                sections: n,
                from: 0.0,
            };
            let (mut batched, mut single) = (input.clone(), input.clone());
            dispersion.apply(&mut batched);
            for _ in 0..n {
                all_pass_sections::<1>(dispersion.a, &mut single);
            }
            assert_eq!(bits(&batched), bits(&single), "{n} sections");
        }
    }
}
