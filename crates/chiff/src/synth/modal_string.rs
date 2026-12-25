//! Strings as banks of resonators, one per partial, driving a body.

use core::f64::consts::{LN_2, PI};

use super::filters::{Biquad, butterworth, filter_all_in_place, magnitude_at, peaking};
use crate::math;

/// Seconds over which the pitch of a note is judged.
const JUDGED: f64 = 0.8;

/// The share of the sample rate below which a string keeps its partials.
pub(crate) const HIGHEST_PARTIAL: f64 = 0.45;

/// Tension of every string in N.
const TENSION: f64 = 750.0;

/// A string sounding at `frequency`, speaking `length` in m, with
/// `inharmonicity` and its `strike` point as a share of the length. Its
/// fundamental decays by 1/e within `decay` s, a partial at f Hz
/// `damping`(f) per s faster. Partials above `corner` Hz are softened by
/// `softening` dB per octave. With a `spread` width, each partial is
/// excited as on average over strike points from 1 − width to 1 + width
/// times `strike`, without the gaps of one point; without, at the strike
/// point.
pub(crate) struct ModalString<'a> {
    pub(crate) frequency: f64,
    pub(crate) length: f64,
    pub(crate) inharmonicity: f64,
    pub(crate) strike: f64,
    pub(crate) decay: f64,
    pub(crate) damping: &'a dyn Fn(f64) -> f64,
    pub(crate) corner: f64,
    pub(crate) softening: f64,
    pub(crate) spread: Option<f64>,
}

/// How a string of a unison differs from the string it is built from:
/// tuned `cents` off, with inharmonicity scaled by `stiffness`, bridge
/// force scaled by `level` and decay `slower`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Detuned {
    pub(crate) cents: f64,
    pub(crate) stiffness: f64,
    pub(crate) level: f64,
    pub(crate) slower: f64,
}

impl Detuned {
    /// The string itself.
    pub(crate) const NONE: Detuned = Detuned {
        cents: 0.0,
        stiffness: 1.0,
        level: 1.0,
        slower: 1.0,
    };
}

impl ModalString<'_> {
    /// Up to `limit` partials below [`HIGHEST_PARTIAL`] times
    /// `sample_rate`.
    pub(crate) fn modes(&self, sample_rate: u32, limit: u32) -> Modes {
        self.detuned_modes(sample_rate, limit, Detuned::NONE, None, None)
    }

    /// Up to `limit` partials below [`HIGHEST_PARTIAL`] times
    /// `sample_rate`, those numbered n where `keep` holds, if given, of
    /// the string `detuned`, each `shift`(n) Hz higher, if given.
    pub(crate) fn detuned_modes(
        &self,
        sample_rate: u32,
        limit: u32,
        detuned: Detuned,
        keep: Option<&dyn Fn(u32) -> bool>,
        shift: Option<&dyn Fn(u32) -> f64>,
    ) -> Modes {
        let rate = f64::from(sample_rate);
        let b = self.inharmonicity * detuned.stiffness;
        let hz_of = partials(self.frequency, b, detuned.cents);
        let numbers: Vec<u32> = (1..=limit)
            .take_while(|&n| hz_of(f64::from(n)) < HIGHEST_PARTIAL * rate)
            .filter(|&n| keep.is_none_or(|keep| keep(n)))
            .collect();
        let modal_mass = TENSION / (8.0 * self.length * self.frequency * self.frequency);
        let dt = 1.0 / rate;
        let mut modes = Modes::new(numbers.len());
        for (k, &number) in numbers.iter().enumerate() {
            let n = f64::from(number);
            let f = hz_of(n) + shift.map_or(0.0, |shift| shift(number));
            let omega = 2.0 * PI * f;
            let loss = (1.0 / self.decay + (self.damping)(f)) / detuned.slower;
            let r = math::exp(-loss * dt);
            let theta = omega * dt;
            let shape = match self.spread {
                Some(width) => spread_shape(n, self.strike, width),
                None => math::sin(PI * n * self.strike),
            };
            modes.hz[k] = f;
            modes.a1[k] = -2.0 * r * math::cos(theta);
            modes.a2[k] = r * r;
            modes.gain[k] = dt * shape / (modal_mass * omega) * r * math::sin(theta);
            modes.shape[k] = shape;
            let voiced = 1.0 / math::sqrt(1.0 + math::pow(f / self.corner, self.softening / 3.0));
            let sign = if number % 2 == 1 { -1.0 } else { 1.0 };
            modes.bridge[k] = sign * detuned.level * voiced * TENSION * n;
            modes.bridge[k] *= PI / self.length;
        }
        modes
    }
}

/// The frequency of partial n of a string sounding at `frequency` with
/// `inharmonicity` b, tuned `cents` off.
fn partials(frequency: f64, b: f64, cents: f64) -> impl Fn(f64) -> f64 {
    let tuned = frequency * math::pow(2.0, cents / 1200.0) / math::sqrt(1.0 + b);
    move |n: f64| n * tuned * math::sqrt(1.0 + b * n * n)
}

/// Whether a string at `frequency` with `inharmonicity` keeps its
/// first partial at `sample_rate`, as [`ModalString::modes`] counts it.
pub(crate) fn keeps_first_partial(frequency: f64, inharmonicity: f64, sample_rate: u32) -> bool {
    partials(frequency, inharmonicity, 0.0)(1.0) < HIGHEST_PARTIAL * f64::from(sample_rate)
}

/// Root mean square of sin(π `n` p) over strike points p from
/// 1 − `width` to 1 + `width` times `strike`.
pub(crate) fn spread_shape(n: f64, strike: f64, width: f64) -> f64 {
    let (from, to) = ((1.0 - width) * strike, (1.0 + width) * strike);
    let w = 2.0 * PI * n;
    let mean = 0.5 - (math::sin(w * to) - math::sin(w * from)) / (2.0 * w * (to - from));
    math::sqrt(mean)
}

/// Partials of a string as two-pole resonators after impulse invariance,
/// driven by a force at the strike point one sample late. `shape` is
/// each partial's displacement at the strike point, `bridge` its force
/// on the bridge, per unit of modal amplitude.
#[derive(Debug, Clone)]
pub(crate) struct Modes {
    pub(crate) hz: Vec<f64>,
    pub(crate) a1: Vec<f64>,
    pub(crate) a2: Vec<f64>,
    pub(crate) gain: Vec<f64>,
    pub(crate) shape: Vec<f64>,
    pub(crate) bridge: Vec<f64>,
}

impl Modes {
    fn new(count: usize) -> Modes {
        Modes {
            hz: vec![0.0; count],
            a1: vec![0.0; count],
            a2: vec![0.0; count],
            gain: vec![0.0; count],
            shape: vec![0.0; count],
            bridge: vec![0.0; count],
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.a1.len()
    }

    /// Force of partial `k` on the bridge while the string is held aside
    /// by a force of 1 at the strike point, before it is let go.
    pub(crate) fn held(&self, k: usize) -> f64 {
        self.bridge[k] * self.gain[k] / (1.0 + self.a1[k] + self.a2[k])
    }

    /// Adds the bridge force of all partials driven by `force` to `out`.
    pub(crate) fn ring(&self, force: &[f64], out: &mut [f64]) {
        resonate(force, out, &self.a1, &self.a2, &self.gain, &self.bridge, 1);
    }

    /// The partials from `start` on, and those before it.
    pub(crate) fn split_at(&self, start: usize) -> (Modes, Modes) {
        let part = |range: core::ops::Range<usize>| Modes {
            hz: self.hz[range.clone()].to_vec(),
            a1: self.a1[range.clone()].to_vec(),
            a2: self.a2[range.clone()].to_vec(),
            gain: self.gain[range.clone()].to_vec(),
            shape: self.shape[range.clone()].to_vec(),
            bridge: self.bridge[range].to_vec(),
        };
        (part(0..start), part(start..self.len()))
    }

    /// The first `count` partials, all if fewer.
    pub(crate) fn take(&self, count: usize) -> Modes {
        let count = count.min(self.len());
        let mut taken = self.clone();
        for values in [
            &mut taken.hz,
            &mut taken.a1,
            &mut taken.a2,
            &mut taken.gain,
            &mut taken.shape,
            &mut taken.bridge,
        ] {
            values.truncate(count);
        }
        taken
    }

    /// Lets the partials of `other` from the `from`th on ring with
    /// these, which they nearly match in frequency and decay, saving their
    /// resonators.
    pub(crate) fn absorb(&mut self, other: &Modes, from: usize) {
        for k in from..self.len().min(other.len()) {
            self.gain[k] = self.gain[k] * self.bridge[k] + other.gain[k] * other.bridge[k];
            self.bridge[k] = 1.0;
        }
    }
}

/// Steps of 0.01 % from the fundamental's period that
/// [`sharpness_cents`] searches coarsely, either way.
const COARSE: i32 = 200;

/// Steps of 0.01 % around the best coarse period that
/// [`sharpness_cents`] then searches, either way.
const FINE: i32 = 9;

/// The most steps of 0.01 % [`sharpness_cents`] searches from the
/// fundamental's period.
const STEPS: usize = (COARSE + FINE) as usize;

/// Cents by which `strings` sound sharp against the fundamental of the
/// first, and so are to be lowered, with its partials starting at
/// `heard` power as radiated: the period at which the partials correlate
/// best, averaged over the time the pitch is judged. Periods within 2 %
/// are searched in steps of 0.1 %, then of 0.01 % around the best.
pub(crate) fn sharpness_cents(strings: &[Modes], heard: &[f64], sample_rate: u32) -> f64 {
    let first = &strings[0];
    let rate = f64::from(sample_rate);
    let amplitude: Vec<f64> = heard.iter().map(|&p| math::sqrt(p)).collect();
    let fundamental = 1.0 / first.hz[0];
    const INSTANTS: i32 = 8;
    let mut sum = 0.0;
    let mut weight = vec![0.0; first.len()];
    let mut cosines = vec![Vec::new(); 2 * STEPS + 1];
    for m in 0..INSTANTS {
        let t = (f64::from(m) + 0.5) / f64::from(INSTANTS) * JUDGED;
        for (k, weight) in weight.iter_mut().enumerate() {
            let (mut re, mut im) = (0.0, 0.0);
            for string in strings.iter().filter(|s| k < s.len()) {
                let a = amplitude[k] * string.bridge[k] / first.bridge[k]
                    * math::pow(string.a2[k], t * rate / 2.0);
                let phase = 2.0 * PI * (string.hz[k] - first.hz[k]) * t;
                re += a * math::cos(phase);
                im += a * math::sin(phase);
            }
            *weight = re * re + im * im;
        }
        let mut correlation = |step: i32| {
            let cosines = &mut cosines[(step + STEPS as i32) as usize];
            if cosines.is_empty() {
                let period = fundamental * (1.0 + f64::from(step) * 1e-4);
                cosines.extend(first.hz.iter().map(|&hz| math::cos(2.0 * PI * hz * period)));
            }
            let mut c = 0.0;
            for (&w, &cos) in weight.iter().zip(cosines.iter()) {
                c += w * cos;
            }
            c
        };
        let (mut best, mut highest) = (0, correlation(0));
        for (from, to, stride) in [(-COARSE, COARSE, 10), (-FINE, FINE, 1)] {
            let around = if stride == 1 { best } else { 0 };
            for step in (around + from..=around + to).step_by(stride) {
                let c = correlation(step);
                if c > highest {
                    best = step;
                    highest = c;
                }
            }
        }
        sum += 1.0 / (1.0 + f64::from(best) * 1e-4) - 1.0;
    }
    1200.0 * math::ln(1.0 + sum / f64::from(INSTANTS)) / LN_2
}

/// By which share of its pitch a string sounds sharp against its
/// fundamental, its partials `heard` each as its number n, how far it lies
/// off n times the pitch, as a share, and its power over the time the pitch
/// is judged: where they best repeat. Silent ones are not off.
pub(crate) fn sharpness_of(heard: &[(f64, f64, f64)]) -> f64 {
    let curve: f64 = heard.iter().map(|&(n, _, power)| power * n * n).sum();
    if curve == 0.0 {
        return 0.0;
    }
    let mut sharp = 0.0;
    for _ in 0..8 {
        let slope: f64 = heard
            .iter()
            .map(|&(n, off, power)| power * n * math::sin(2.0 * PI * n * (off - sharp)))
            .sum();
        sharp += slope / (2.0 * PI * curve);
    }
    sharp
}

/// Cents by which to retune `strings` onto their note, see
/// [`sharpness_cents`], as the first is heard through `gain_at`: the
/// square of each partial's held force through it.
pub(crate) fn retune(strings: &[Modes], gain_at: impl Fn(f64) -> f64, sample_rate: u32) -> f64 {
    retune_below(strings, gain_at, sample_rate, f64::INFINITY)
}

/// [`retune`], with the partials of the first string at or above
/// `below` Hz not heard.
pub(crate) fn retune_below(
    strings: &[Modes],
    gain_at: impl Fn(f64) -> f64,
    sample_rate: u32,
    below: f64,
) -> f64 {
    let first = &strings[0];
    let heard: Vec<f64> = (0..first.len())
        .map(|k| {
            if first.hz[k] >= below {
                0.0
            } else {
                math::pow(first.held(k) * gain_at(first.hz[k]), 2.0)
            }
        })
        .collect();
    -sharpness_cents(strings, &heard, sample_rate)
}

/// A broad hill in what a body radiates: `gain` times as much at `hz`, the
/// narrower the higher `quality`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hill {
    pub(crate) hz: f64,
    pub(crate) gain: f64,
    pub(crate) quality: f64,
}

/// A body shaping what it radiates by a second-order high-pass at `lowest`
/// Hz, a low-pass at `highest` Hz and, if given, a [`Hill`].
pub(crate) struct Body {
    sample_rate: u32,
    filters: Vec<Biquad>,
}

impl Body {
    pub(crate) fn new(sample_rate: u32, lowest: f64, highest: f64, hill: Option<Hill>) -> Body {
        let mut filters = vec![
            butterworth(lowest, sample_rate, true),
            butterworth(highest, sample_rate, false),
        ];
        filters.extend(hill.map(|h| peaking(h.hz, h.gain, h.quality, sample_rate)));
        Body {
            sample_rate,
            filters,
        }
    }

    /// Magnitude of the response at `hz`.
    pub(crate) fn gain_at(&self, hz: f64) -> f64 {
        let mut gain = 1.0;
        for &filter in &self.filters {
            gain *= magnitude_at(filter, hz, self.sample_rate);
        }
        gain
    }

    /// The sound radiated by `force` on the bridge, in place.
    pub(crate) fn radiate(&self, force: &mut [f64]) {
        filter_all_in_place(&self.filters, force);
    }
}

/// Adds to `out` the outputs of two-pole resonators y = `b` x − `a1` y₁
/// − `a2` y₂, weighted by `w`, each driven by `input` `delay` samples
/// late. Eight run side by side; each four are summed before they are
/// added.
pub(crate) fn resonate(
    input: &[f64],
    out: &mut [f64],
    a1: &[f64],
    a2: &[f64],
    b: &[f64],
    w: &[f64],
    delay: usize,
) {
    resonate_from(input, out, a1, a2, b, w, delay, &[], false);
}

/// [`resonate_from`] goes through its samples so many at a time, and looks
/// before each time which resonators have died away.
const BLOCK: usize = 128;

/// The last two outputs of a resonator that has died away lie below this,
/// its input over or 0 from there on: 70 orders of magnitude below
/// [`SOUNDS`], and far above the smallest numbers, which are slow.
const DIED: f64 = 1e-290;

/// A sum that resonators died away add nothing to is at least this.
const SOUNDS: f64 = 1e-220;

/// Eight resonators side by side: their coefficients and last two outputs.
struct Eight<'a> {
    a1: &'a [f64],
    a2: &'a [f64],
    b: &'a [f64],
    w: &'a [f64],
    last: [f64; 8],
    before: [f64; 8],
    /// How many of them have not died away.
    sounding: usize,
}

impl Eight<'_> {
    /// Adds samples `from` on to `out`, as many as it has, the input at
    /// each sample given by `x`.
    fn add(&mut self, from: usize, x: impl Fn(usize) -> f64, out: &mut [f64]) {
        // Of known length, the compiler works on several at once.
        let of = |x: &[f64]| -> [f64; 8] { core::array::from_fn(|j| x[j]) };
        let (p, q, c, v) = (of(self.a1), of(self.a2), of(self.b), of(self.w));
        let (mut u, mut before) = (self.last, self.before);
        for (i, out) in (from..).zip(out) {
            let x = x(i);
            let mut y = [0.0; 8];
            for j in 0..8 {
                y[j] = c[j] * x - p[j] * u[j] - q[j] * before[j];
            }
            *out = *out
                + (v[0] * y[0] + v[1] * y[1] + v[2] * y[2] + v[3] * y[3])
                + (v[4] * y[4] + v[5] * y[5] + v[6] * y[6] + v[7] * y[7]);
            before = u;
            u = y;
        }
        (self.last, self.before) = (u, before);
    }
}

/// A resonator left out since it died away: which of which eight, from
/// which sample, and its last two outputs there.
struct Died {
    eight: usize,
    lane: usize,
    at: usize,
    last: f64,
    before: f64,
}

/// [`resonate`], the resonators sounding already: `states` holds the last
/// two outputs of each, y₁ and y₂; none: silent before.
///
/// A resonator that has died away is left out from there on, or it would
/// go on into numbers so small that a processor takes many times as long
/// over each. That changes no bit where the sum still sounds, since what
/// it would add is lost in it; from where the sum does not, all are
/// computed, those left out from where they were.
///
/// With `ends` they stay left out instead, and nothing more is added once
/// all have died away: what is lost lies below 1e-220, and no sample is
/// computed in small numbers.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resonate_from(
    input: &[f64],
    out: &mut [f64],
    a1: &[f64],
    a2: &[f64],
    b: &[f64],
    w: &[f64],
    delay: usize,
    states: &[(f64, f64)],
    ends: bool,
) {
    let count = a1.len().div_ceil(8) * 8;
    let padded = |x: &[f64]| {
        let mut p = vec![0.0; count];
        p[..x.len()].copy_from_slice(x);
        p
    };
    let (p, q, c, v) = (padded(a1), padded(a2), padded(b), padded(w));
    let driven = (input.len() + delay).min(out.len());
    let x = |i: usize| {
        if i >= delay && i < driven {
            input[i - delay]
        } else {
            0.0
        }
    };
    // From here on the input is silent: where it ends, or after its last
    // sample that is not 0.
    let last = input.iter().rposition(|&x| x != 0.0);
    let silent = last.map_or(0, |last| last + 1 + delay).min(driven);
    let state = |k: usize| states.get(k).copied().unwrap_or((0.0, 0.0));
    let mut eights: Vec<Eight> = (0..count)
        .step_by(8)
        .map(|k| Eight {
            a1: &p[k..k + 8],
            a2: &q[k..k + 8],
            b: &c[k..k + 8],
            w: &v[k..k + 8],
            last: core::array::from_fn(|j| state(k + j).0),
            before: core::array::from_fn(|j| state(k + j).1),
            sounding: 8,
        })
        .collect();
    // Whether resonators are left out where they have died away: until the
    // sum has itself.
    let mut leaving = true;
    let mut died: Vec<Died> = Vec::new();
    let mut gone = vec![[false; 8]; eights.len()];
    let mut sums = [0.0; BLOCK];
    let mut outputs = Vec::with_capacity(eights.len());
    for (from, block) in (0..).step_by(BLOCK).zip(out.chunks_mut(BLOCK)) {
        if !leaving || from < silent {
            for eight in &mut eights {
                eight.add(from, x, block);
            }
            continue;
        }
        for (k, eight) in eights.iter_mut().enumerate() {
            for lane in 0..8 {
                let (last, before) = (eight.last[lane], eight.before[lane]);
                if !gone[k][lane] && last.abs() < DIED && before.abs() < DIED {
                    if !ends {
                        died.push(Died {
                            eight: k,
                            lane,
                            at: from,
                            last,
                            before,
                        });
                    }
                    (eight.last[lane], eight.before[lane]) = (0.0, 0.0);
                    gone[k][lane] = true;
                    eight.sounding -= 1;
                }
            }
        }
        if ends && eights.iter().all(|eight| eight.sounding == 0) {
            break;
        }
        sums[..block.len()].copy_from_slice(block);
        outputs.clear();
        outputs.extend(eights.iter().map(|eight| (eight.last, eight.before)));
        for eight in eights.iter_mut().filter(|eight| eight.sounding > 0) {
            eight.add(from, x, block);
        }
        if !died.is_empty() && !block.iter().all(|sum| sum.abs() >= SOUNDS) {
            leaving = false;
            block.copy_from_slice(&sums[..block.len()]);
            for (eight, &(last, before)) in eights.iter_mut().zip(&outputs) {
                (eight.last, eight.before) = (last, before);
            }
            for left in &died {
                let eight = &mut eights[left.eight];
                let (p, q, c) = (eight.a1[left.lane], eight.a2[left.lane], eight.b[left.lane]);
                let (mut u, mut before) = (left.last, left.before);
                for i in left.at..from {
                    let y = c * x(i) - p * u - q * before;
                    before = u;
                    u = y;
                }
                (eight.last[left.lane], eight.before[left.lane]) = (u, before);
            }
            for eight in &mut eights {
                eight.add(from, x, block);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(frequency: f64, inharmonicity: f64) -> Modes {
        ModalString {
            frequency,
            length: 0.65,
            inharmonicity,
            strike: 0.4,
            decay: 1.0,
            damping: &|_| 0.0,
            corner: 3000.0,
            softening: 10.0,
            spread: Some(0.1),
        }
        .modes(20_000, 120)
    }

    /// [`resonate`] with every resonator computed to the end.
    fn resonate_all(input: &[f64], out: &mut [f64], a1: &[f64], a2: &[f64], w: &[f64]) {
        let at = |x: &[f64], j: usize| x.get(j).copied().unwrap_or(0.0);
        for k in (0..a1.len()).step_by(8) {
            let (mut u, mut before) = ([0.0; 8], [0.0; 8]);
            for (i, out) in out.iter_mut().enumerate() {
                let x = at(input, i.wrapping_sub(1));
                let y: [f64; 8] =
                    core::array::from_fn(|j| x - at(a1, k + j) * u[j] - at(a2, k + j) * before[j]);
                let v: [f64; 8] = core::array::from_fn(|j| at(w, k + j));
                *out = *out
                    + (v[0] * y[0] + v[1] * y[1] + v[2] * y[2] + v[3] * y[3])
                    + (v[4] * y[4] + v[5] * y[5] + v[6] * y[6] + v[7] * y[7]);
                (before, u) = (u, y);
            }
        }
    }

    /// Resonators that have died away are left out without a bit of the sum
    /// changing, and are not where the sum is silent itself.
    #[test]
    fn leaves_out_resonators_died_away_to_the_bit() {
        let of = |hz: f64, loss: f64| {
            let r = (-loss / 48_000.0f64).exp();
            let turn = core::f64::consts::TAU * hz / 48_000.0;
            (-2.0 * r * turn.cos(), r * r)
        };
        // As long as the sum and silent after its start, as a board's.
        let mut input = vec![0.0; 48_000];
        input[..3].copy_from_slice(&[1.0, -0.5, 0.25]);
        input[40] = -0.0;
        // Those that sound for long, the others dying within half a second:
        // alone, among the first eight, the last of all, and none.
        for (count, lasting) in [(1, 0..1), (20, 0..1), (20, 0..9), (20, 19..20), (20, 0..0)] {
            let poles: Vec<(f64, f64)> = (0..count)
                .map(|k| {
                    let loss = if lasting.contains(&k) { 2.0 } else { 3000.0 };
                    of(200.0 * (1.0 + k as f64), loss)
                })
                .collect();
            let a1: Vec<f64> = poles.iter().map(|p| p.0).collect();
            let a2: Vec<f64> = poles.iter().map(|p| p.1).collect();
            let weights: Vec<f64> = (0..count).map(|k| 0.5 + k as f64).collect();
            let mut got = vec![0.0; 48_000];
            resonate(&input, &mut got, &a1, &a2, &vec![1.0; count], &weights, 1);
            let mut want = vec![0.0; 48_000];
            resonate_all(&input, &mut want, &a1, &a2, &weights);
            let same = got
                .iter()
                .zip(&want)
                .all(|(a, b)| a.to_bits() == b.to_bits());
            assert!(same, "{count} {lasting:?}");
            assert_eq!(got[47_999].abs() > 1e-3, !lasting.is_empty());
        }
    }

    /// With `ends`, what has died away stays left out: silence from where
    /// all have, and before it the sum to within what cannot be heard.
    #[test]
    fn ends_in_silence_once_all_have_died_away() {
        let turn = core::f64::consts::TAU / 48_000.0;
        let poles = |k: usize| {
            let r = (-(2000.0 + 300.0 * k as f64) / 48_000.0f64).exp();
            (-2.0 * r * (turn * 200.0 * (1.0 + k as f64)).cos(), r * r)
        };
        let a1: Vec<f64> = (0..20).map(|k| poles(k).0).collect();
        let a2: Vec<f64> = (0..20).map(|k| poles(k).1).collect();
        let ones = vec![1.0; 20];
        let mut input = vec![0.0; 48_000];
        input[..3].copy_from_slice(&[1.0, -0.5, 0.25]);
        let mut all = vec![0.0; 48_000];
        resonate_from(&input, &mut all, &a1, &a2, &ones, &ones, 0, &[], false);
        let mut ending = vec![0.0; 48_000];
        resonate_from(&input, &mut ending, &a1, &a2, &ones, &ones, 0, &[], true);
        assert_eq!(all[..4800], ending[..4800]);
        assert!(all.iter().zip(&ending).all(|(a, b)| (a - b).abs() < 1e-200));
        assert!(all[24_000..].iter().any(|&x| x != 0.0));
        assert!(ending[24_000..].iter().all(|&x| x.to_bits() == 0));
    }

    #[test]
    fn keeps_the_partials_below_the_band() {
        let modes = string(1000.0, 1e-3);
        assert!((modes.hz[0] - 1000.0).abs() < 1e-9);
        assert_eq!(modes.len(), 8);
        assert!(modes.hz[7] < 9000.0);
        assert!(string(9000.0, 0.0).hz.is_empty());
    }

    #[test]
    fn lowers_a_stiff_string_only() {
        let retuned = |modes: Modes| retune(&[modes], |_| 1.0, 20_000);
        assert_eq!(retuned(string(200.0, 0.0)), 0.0);
        assert!(retuned(string(200.0, 1e-3)) < 0.0);
    }
}
