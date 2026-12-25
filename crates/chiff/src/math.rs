//! The libm functions the models call.

use crate::pitch::{A4_HZ, A4_KEY};

pub(crate) fn sin(x: f64) -> f64 {
    x.sin()
}

pub(crate) fn cos(x: f64) -> f64 {
    x.cos()
}

pub(crate) fn tan(x: f64) -> f64 {
    x.tan()
}

pub(crate) fn asin(x: f64) -> f64 {
    x.asin()
}

pub(crate) fn acos(x: f64) -> f64 {
    x.acos()
}

pub(crate) fn atan(x: f64) -> f64 {
    x.atan()
}

pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}

pub(crate) fn exp(x: f64) -> f64 {
    x.exp()
}

pub(crate) fn ln(x: f64) -> f64 {
    x.ln()
}

pub(crate) fn pow(x: f64, y: f64) -> f64 {
    x.powf(y)
}

pub(crate) fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// The larger of `a` and `b`, NaN if either is, so that a setting of NaN
/// is still refused where it is checked.
pub(crate) fn max(a: f64, b: f64) -> f64 {
    if a > b || a.is_nan() { a } else { b }
}

/// The smaller of `a` and `b`, NaN if either is, so that a setting of NaN
/// is still refused where it is checked.
pub(crate) fn min(a: f64, b: f64) -> f64 {
    if a < b || a.is_nan() { a } else { b }
}

/// `hz` as a MIDI note at A4 = 440 Hz, fractions included: where fitted
/// curves are read; the inverse of [`crate::pitch::hz_of`].
pub(crate) fn note_of(hz: f64) -> f64 {
    f64::from(A4_KEY) + 12.0 * ln(hz / A4_HZ) / core::f64::consts::LN_2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, near};

    const VALUES: &str = include_str!("../fixtures/values.txt");

    #[test]
    fn keeps_nan() {
        let nan = f64::NAN;
        for (a, b) in [(nan, 1.0), (1.0, nan), (nan, nan)] {
            assert!(max(a, b).is_nan() && min(a, b).is_nan(), "{a} {b}");
        }
        assert_eq!((max(-1.0, 2.0), min(-1.0, 2.0)), (2.0, -1.0));
        assert_eq!((max(2.0, -1.0), min(2.0, -1.0)), (2.0, -1.0));
    }

    #[test]
    fn gives_notes_as_expected() {
        let mut checked = 0;
        for line in fields(VALUES).filter(|line| line[0] == "hz") {
            let hz = double(line[1]);
            let got = note_of(hz);
            assert!(near(got, double(line[3])), "{hz}: {got:e}");
            checked += 1;
        }
        assert_eq!(checked, 78 + 8);
    }
}
