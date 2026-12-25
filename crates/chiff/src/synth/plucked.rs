//! Strings plucked by a fingertip.

use core::f64::consts::PI;

use super::additive::finish_tone;
use super::curve::{Curve, curve_at};
use super::filters::{butterworth, filter_in_place};
use super::let_go::{INAUDIBLE, Level, Ringing, damping};
use super::modal_string::{Body, Hill, ModalString, Modes, keeps_first_partial, retune};
use super::{TAPS, double_rate, render_rate, rise, white_noise};
use crate::math;
use crate::random::{seed_for, seed_of};
use crate::renderer::Scratch;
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

/// One string of a plucked tone: sounding at `frequency`, set going at
/// `start` by `excitation`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PluckedNote {
    pub(crate) frequency: f64,
    pub(crate) start: Micros,
    pub(crate) excitation: FingerPluck,
}

/// What a family of plucked strings brings to [`synthesize_plucked`], each
/// by note: how long the fundamental rings (`decays`, in s to 1/e), the
/// loss per s towards which higher partials decay (`upper_losses`,
/// partial n getting there by 1 − e^(−(n − 1) / `loss_ramp`)), the
/// multiple of the fundamental above which a fingertip softens the
/// partials (`corners`, by `softening` dB per octave), the strike point
/// as a share of the string (`strikes`, spread from 1 − `spread_width`
/// to 1 + `spread_width` times it) and the inharmonicity (`stiffness`);
/// and where the body radiates, from `body_lowest` to `body_highest` Hz,
/// most around its `body_hill`, and how it is knocked by a pluck (`knock`).
/// A fundamental falls by `drops` dB more than that within [`DROPS`], by note.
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
    pub(crate) body_hill: Option<Hill>,
    pub(crate) knock: Option<Knock>,
    pub(crate) loss_ramp: f64,
    pub(crate) spread_width: f64,
    pub(crate) scatter: f64,
    pub(crate) treble_losses: &'static Curve,
    pub(crate) treble_from: f64,
    pub(crate) softening: f64,
    pub(crate) drops: &'static Curve,
}

/// The wood of a body knocked as a string slips off the finger: resonances
/// that all strings share, each `(Hz, dB)`, dying away by 1/e within
/// `decay` s; together `levels` dB, by note, below the string as it is
/// heard at first.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Knock {
    pub(crate) modes: &'static [(f64, f64)],
    pub(crate) decay: f64,
    pub(crate) levels: &'static Curve,
}

/// How long the quick first fall of a fundamental takes to 1/e, in s: 46 to
/// 73 ms as fitted to the harps of VCSL.
pub(crate) const DROPS: f64 = 0.06;

/// The fade at the end of every plucked tone.
const RELEASE: Micros = Micros(80_000);

/// The peak a plucked tone is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// Appends a tone of plucked `strings` of `model`, `duration` long at
/// `sample_rate`, to `out`: each string set going by its excitation, all
/// driving one body, which rings by itself only where `model` has a
/// [`Knock`], rendered at [`render_rate`], faded out over [`RELEASE`] and normalised to
/// [`PEAK`]. The strings are lowered as tuners do, see [`retune`].
/// Rendered at half of `sample_rate`, the tone has an even number of
/// samples: one fewer than `duration` holds where that number is odd.
pub(crate) fn synthesize_plucked(
    strings: &[PluckedNote],
    sample_rate: u32,
    model: &PluckedModel,
    duration: Micros,
    out: &mut Vec<f32>,
) {
    synthesize_plucked_seeded(strings, sample_rate, model, duration, 0, out);
}

/// [`synthesize_plucked`], the noise of each fingertip's rustle
/// drawn for `seed` and the string's pitch; seed 0 draws as
/// [`synthesize_plucked`] does.
pub(crate) fn synthesize_plucked_seeded(
    strings: &[PluckedNote],
    sample_rate: u32,
    model: &PluckedModel,
    duration: Micros,
    seed: u64,
    out: &mut Vec<f32>,
) {
    let count = samples_for(duration, render_rate(sample_rate)) as usize;
    let mut sound = sound(strings, sample_rate, model, count, None, seed);
    finish_tone(&mut sound, sample_rate, RELEASE, PEAK, out);
}

/// The gains [`synthesize_plucked`] and then note loudness set the tone of
/// `strings`, `duration` long, to its level by.
pub(crate) fn plucked_level(
    strings: &[PluckedNote],
    sample_rate: u32,
    model: &PluckedModel,
    duration: Micros,
    scratch: &mut Scratch,
) -> Level {
    let count = samples_for(duration, render_rate(sample_rate)) as usize;
    let sound = sound(strings, sample_rate, model, count, None, 0);
    Level::of(sound, None, sample_rate, RELEASE, PEAK, scratch)
}

/// `count` samples of the tone [`synthesize_plucked`] gives `strings` from
/// sample `held` on, before it is levelled, a hand laid on the strings there
/// stopping them: they fall to 1/e every `stopped` s, and those not plucked by
/// then stay silent. The body, where it has a [`Knock`], rings on.
pub(crate) fn plucked_let_go(
    strings: &[PluckedNote],
    sample_rate: u32,
    model: &PluckedModel,
    held: usize,
    count: usize,
    stopped: f64,
) -> Vec<f64> {
    let times = (sample_rate / render_rate(sample_rate)) as usize;
    // A little after `held`, where the interpolation to the full rate no
    // longer reaches back before it.
    let from = held.div_ceil(times) + TAPS;
    let until = (held + count).div_ceil(times) + TAPS;
    let stop = Some((from, stopped));
    sound(strings, sample_rate, model, until, stop, 0)[held..held + count].to_vec()
}

/// The tone of [`synthesize_plucked_seeded`], `count` samples at the rate it
/// is rendered at, before it fades and is levelled; the strings stopped from
/// a sample there on, falling to 1/e within a time in s, where given.
fn sound(
    strings: &[PluckedNote],
    sample_rate: u32,
    model: &PluckedModel,
    count: usize,
    stop: Option<(usize, f64)>,
    seed: u64,
) -> Vec<f64> {
    let rate = render_rate(sample_rate);
    let body = Body::new(rate, model.body_lowest, model.body_highest, model.body_hill);
    let mut bridge = vec![0.0; count];
    let mut wood = vec![
        0.0;
        if model.knock.is_some() {
            bridge.len()
        } else {
            0
        }
    ];
    for string in strings {
        let noise_seed = seed_for(seed_of(string.frequency), seed as i64);
        let finger = string.excitation;
        let gain = finger.gain;
        let modes = tuned_modes(string.frequency, rate, &body, model);
        let dispersion = Dispersion::over(rate, model.scatter, 1.0 / string.frequency);
        let start = samples_for(string.start, rate) as usize;
        let slip = start + samples_for(finger.touch, rate) as usize;
        if stop.is_some_and(|(from, _)| slip >= from) {
            continue;
        }
        ring(
            &modes.dropping(curve_at(model.drops, string.frequency), DROPS, rate),
            slip,
            &mut bridge,
            samples_for(finger.release, rate) as usize,
            gain,
            &dispersion,
            rate,
        );
        rustle(
            &mut bridge,
            start,
            slip,
            rate,
            gain * from_db(-finger.touch_level) * swing(&modes),
            noise_seed,
        );
        if let Some(knock) = &model.knock {
            let below = curve_at(knock.levels, string.frequency);
            let level = gain * from_db(-below) * heard(&modes, &body);
            let from = slip.min(wood.len());
            knock.ring(level, rate, &mut wood[from..]);
        }
    }
    if let Some((from, seconds)) = stop {
        let falls = damping(seconds, rate);
        let mut left = 1.0;
        for value in bridge.iter_mut().skip(from) {
            left *= falls;
            *value *= left;
        }
    }
    body.radiate(&mut bridge);
    for (value, wood) in bridge.iter_mut().zip(&wood) {
        *value += wood;
    }
    if rate == sample_rate {
        bridge
    } else {
        double_rate(&bridge)
    }
}

/// Whether a string of `model` at `frequency` keeps a partial at
/// `sample_rate`, as [`tuned_modes`] counts them before it lowers the
/// string.
pub(crate) fn keeps_a_partial(frequency: f64, sample_rate: u32, model: &PluckedModel) -> bool {
    let inharmonicity = curve_at(model.stiffness, frequency);
    keeps_first_partial(frequency, inharmonicity, render_rate(sample_rate))
}

/// Partials of a string of `model` at `frequency` at `rate`, lowered until it sounds at `frequency` through
/// `body`.
fn tuned_modes(frequency: f64, rate: u32, body: &Body, model: &PluckedModel) -> Modes {
    let treble = curve_at(model.treble_losses, frequency);
    let decay = curve_at(model.decays, frequency);
    let extra = math::max(0.0, curve_at(model.upper_losses, frequency) - 1.0 / decay);
    let ramp = model.loss_ramp;
    let damping = |f: f64| {
        (extra + treble * math::max(0.0, f - model.treble_from) / 1000.0)
            * (1.0 - (-(f / frequency - 1.0) / ramp).exp())
    };
    let string = |cents: f64| ModalString {
        frequency: frequency * 2f64.powf(cents / 1200.0),
        length: 0.65,
        inharmonicity: curve_at(model.stiffness, frequency),
        strike: curve_at(model.strikes, frequency),
        decay,
        damping: &damping,
        corner: frequency * curve_at(model.corners, frequency),
        softening: model.softening,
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
        sum += modes.held(k).powf(2.0);
    }
    (sum / 2.0).sqrt()
}

/// [`swing`] as `body` radiates it.
fn heard(modes: &Modes, body: &Body) -> f64 {
    let mut sum = 0.0;
    for k in 0..modes.len() {
        sum += (modes.held(k) * body.gain_at(modes.hz[k])).powf(2.0);
    }
    (sum / 2.0).sqrt()
}

impl Knock {
    /// Adds the knock to `out` from its start, `level` its root mean square
    /// at first, until it has fallen by 70 dB.
    fn ring(&self, level: f64, rate: u32, out: &mut [f64]) {
        let rate = f64::from(rate);
        let lasts = (8.0 * self.decay * rate) as usize;
        let r = (-1.0 / (self.decay * rate)).exp();
        let mut power = 0.0;
        for &(_, db) in self.modes {
            power += from_db(db).powf(2.0) / 2.0;
        }
        let gain = level / power.sqrt();
        for &(hz, db) in self.modes {
            let theta = 2.0 * PI * hz / rate;
            let (a1, a2) = (2.0 * r * theta.cos(), r * r);
            let (mut before, mut now) = (0.0, gain * from_db(db) * r * theta.sin());
            for value in out.iter_mut().skip(1).take(lasts) {
                *value += now;
                (before, now) = (now, a1 * now - a2 * before);
            }
        }
    }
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
        let rise = (i as f64 / whole).powf(2.0);
        let end = math::min(1.0, (length - i) as f64 / stop);
        bridge[from + i] += gain * value * rise * end;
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
    rate: u32,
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
    for (i, group) in groups.iter().enumerate() {
        let ringing = Ringing::of([group], rate);
        let mut lasts = ringing.lasts();
        if i == 1 {
            lasts = lasts.saturating_add(dispersion.lasts());
        }
        let lasts = lasts.min(length);
        let mut out = ringing.force(0, lasts, lasts, 1.0);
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

    /// How many samples it rings on after its input before that is
    /// inaudible.
    fn lasts(&self) -> usize {
        let one = INAUDIBLE.ln() / self.a.abs().ln();
        (f64::from(self.sections) * one) as usize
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
    (1.0 - a * a) / (1.0 + 2.0 * a * omega.cos() + a * a)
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
        let input: Vec<f64> = (0..64).map(|i| (f64::from(i) * 0.7).sin()).collect();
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
