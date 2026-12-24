//! Filter sections.

use core::f64::consts::{PI, SQRT_2};

use crate::math;

/// A biquad's coefficients, `a0` = 1.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Biquad {
    pub(crate) b0: f64,
    pub(crate) b1: f64,
    pub(crate) b2: f64,
    pub(crate) a1: f64,
    pub(crate) a2: f64,
}

/// Second-order Butterworth high-pass or low-pass at `cutoff` Hz, by the
/// bilinear transform. Above half the rate, where the transform would give
/// a filter that rings up without end, the low-pass lets all through and
/// the high-pass nothing.
pub(crate) fn butterworth(cutoff: f64, sample_rate: u32, high_pass: bool) -> Biquad {
    if 2.0 * cutoff > f64::from(sample_rate) {
        return Biquad {
            b0: if high_pass { 0.0 } else { 1.0 },
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        };
    }
    let w = 2.0 * PI * cutoff / f64::from(sample_rate);
    let alpha = math::sin(w) / SQRT_2;
    let (cos, a0) = (math::cos(w), 1.0 + alpha);
    let edge = if high_pass { 1.0 + cos } else { 1.0 - cos };
    Biquad {
        b0: edge / 2.0 / a0,
        b1: (if high_pass { -edge } else { edge }) / a0,
        b2: edge / 2.0 / a0,
        a1: -2.0 * cos / a0,
        a2: (1.0 - alpha) / a0,
    }
}

/// A resonance at `hz` with `bandwidth` in Hz: with a gain of about
/// `peak` at `hz` if given, else of 1 at 0 Hz.
pub(crate) fn resonator(hz: f64, bandwidth: f64, sample_rate: u32, peak: Option<f64>) -> Biquad {
    let rate = f64::from(sample_rate);
    let r = math::exp(-PI * bandwidth / rate);
    let theta = 2.0 * PI * hz / rate;
    let (a1, a2) = (-2.0 * r * math::cos(theta), r * r);
    Biquad {
        b0: match peak {
            None => 1.0 + a1 + a2,
            Some(peak) => peak * (1.0 - r) * 2.0 * math::sin(theta),
        },
        b1: 0.0,
        b2: 0.0,
        a1,
        a2,
    }
}

/// A hill (or, below 1, a dip) in the response around `hz`: a gain of
/// `peak` there, falling back to 1 on both sides, the faster the higher
/// `quality`.
pub(crate) fn peaking(hz: f64, peak: f64, quality: f64, sample_rate: u32) -> Biquad {
    let w = 2.0 * PI * hz / f64::from(sample_rate);
    let alpha = math::sin(w) / (2.0 * quality);
    let root = math::sqrt(peak);
    let (cos, a0) = (math::cos(w), 1.0 + alpha / root);
    Biquad {
        b0: (1.0 + alpha * root) / a0,
        b1: -2.0 * cos / a0,
        b2: (1.0 - alpha * root) / a0,
        a1: -2.0 * cos / a0,
        a2: (1.0 - alpha / root) / a0,
    }
}

/// One-pole low-pass at `cutoff` Hz.
pub(crate) fn one_pole_low_pass(cutoff: f64, sample_rate: u32) -> Biquad {
    let k = 1.0 - math::exp(-2.0 * PI * cutoff / f64::from(sample_rate));
    Biquad {
        b0: k,
        b1: 0.0,
        b2: 0.0,
        a1: k - 1.0,
        a2: 0.0,
    }
}

/// The complex response of `filter` at `hz`, real and imaginary part.
pub(crate) fn response_at(filter: Biquad, hz: f64, sample_rate: u32) -> (f64, f64) {
    response_on(filter, Angle::at(hz, sample_rate))
}

/// The angle of `hz` at a sample rate, and twice it, by cosine and sine:
/// what [`response_on`] evaluates a filter at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Angle {
    c1: f64,
    s1: f64,
    c2: f64,
    s2: f64,
}

impl Angle {
    // parity: 7
    pub(crate) fn at(hz: f64, sample_rate: u32) -> Angle {
        let w = 2.0 * PI * hz / f64::from(sample_rate);
        let (c1, s1) = (math::cos(w), math::sin(w));
        let (c2, s2) = (math::cos(2.0 * w), math::sin(2.0 * w));
        Angle { c1, s1, c2, s2 }
    }
}

/// [`response_at`] at `angle`.
// parity: 7
pub(crate) fn response_on(filter: Biquad, angle: Angle) -> (f64, f64) {
    let Angle { c1, s1, c2, s2 } = angle;
    let Biquad { b0, b1, b2, a1, a2 } = filter;
    let (nr, ni) = (b0 + b1 * c1 + b2 * c2, -b1 * s1 - b2 * s2);
    let (dr, di) = (1.0 + a1 * c1 + a2 * c2, -a1 * s1 - a2 * s2);
    let d = dr * dr + di * di;
    ((nr * dr + ni * di) / d, (ni * dr - nr * di) / d)
}

/// The magnitude of `filter`'s response at `hz`, the length of
/// [`response_at`].
// parity: 7
pub(crate) fn magnitude_at(filter: Biquad, hz: f64, sample_rate: u32) -> f64 {
    let (re, im) = response_at(filter, hz, sample_rate);
    math::sqrt(re * re + im * im)
}

/// `values` through each of `filters` in turn, in place, from rest: as
/// [`filter_in_place`] for each, up to four in one pass.
pub(crate) fn filter_all_in_place(filters: &[Biquad], values: &mut [f64]) {
    let (chunks, rest) = filters.as_chunks::<4>();
    for chunk in chunks {
        cascade(chunk, values);
    }
    match *rest {
        [] => {}
        [a] => cascade(&[a], values),
        [a, b] => cascade(&[a, b], values),
        [a, b, c] => cascade(&[a, b, c], values),
        _ => unreachable!(),
    }
}

/// `values` through `N` filters in one pass, each sample through them
/// in turn, as [`filter_in_place`] computes each.
fn cascade<const N: usize>(filters: &[Biquad; N], values: &mut [f64]) {
    let mut state = [[0.0; 4]; N];
    for value in values {
        let mut x = *value;
        for (filter, [x1, x2, y1, y2]) in filters.iter().zip(&mut state) {
            let Biquad { b0, b1, b2, a1, a2 } = *filter;
            let y = b0 * x + b1 * *x1 + b2 * *x2 - a1 * *y1 - a2 * *y2;
            (*x2, *x1, *y2, *y1) = (*x1, x, *y1, y);
            x = y;
        }
        *value = x;
    }
}

/// `values` through `filter`, in place, from rest.
pub(crate) fn filter_in_place(filter: Biquad, values: &mut [f64]) {
    filter_on(filter, &mut [0.0; 4], values);
}

/// `values` through `filter`, in place, from `state`, which is left where
/// the next values go on.
pub(crate) fn filter_on(filter: Biquad, state: &mut [f64; 4], values: &mut [f64]) {
    let Biquad { b0, b1, b2, a1, a2 } = filter;
    let [mut x1, mut x2, mut y1, mut y2] = *state;
    for value in values {
        let x = *value;
        let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
        *value = y;
    }
    *state = [x1, x2, y1, y2];
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::FRAC_1_SQRT_2;

    #[test]
    fn passes_all_or_nothing_at_a_cutoff_above_half_the_rate() {
        let through = |high_pass| {
            let mut values = [1.0, -0.5, 0.25];
            filter_in_place(butterworth(6500.0, 11_025, high_pass), &mut values);
            values
        };
        assert_eq!(through(false), [1.0, -0.5, 0.25]);
        assert_eq!(through(true), [0.0; 3]);
    }

    #[test]
    fn passes_and_stops_as_butterworth() {
        let rate = 48_000;
        let high = butterworth(1000.0, rate, true);
        let low = butterworth(1000.0, rate, false);
        let near = |got: f64, want: f64| (got - want).abs() < 1e-9;
        assert!(near(magnitude_at(low, 0.0, rate), 1.0));
        assert!(near(magnitude_at(high, 0.0, rate), 0.0));
        assert!(near(magnitude_at(low, 24_000.0, rate), 0.0));
        assert!(near(magnitude_at(high, 24_000.0, rate), 1.0));
        assert!(near(magnitude_at(low, 1000.0, rate), FRAC_1_SQRT_2));
        assert!(near(magnitude_at(high, 1000.0, rate), FRAC_1_SQRT_2));
        let mut impulse = [1.0, 0.0, 0.0];
        filter_in_place(low, &mut impulse);
        assert_eq!(impulse[..2], [low.b0, low.b1 - low.a1 * low.b0]);
    }
}
