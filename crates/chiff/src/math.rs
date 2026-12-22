//! The libm functions the models call, one wrapper each, named as Dart's
//! `dart:math` names them, which the models were ported from.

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

/// The natural logarithm, Dart's `log`.
pub(crate) fn ln(x: f64) -> f64 {
    x.ln()
}

pub(crate) fn pow(x: f64, y: f64) -> f64 {
    x.powf(y)
}

/// Correctly rounded everywhere, as Dart's `sqrt`.
pub(crate) fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// The larger of `a` and `b` as Dart's `max` has it: NaN if either is,
/// 0 above −0.
pub(crate) fn max(a: f64, b: f64) -> f64 {
    // parity: 9
    if a > b {
        a
    } else if a < b {
        b
    } else if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a.is_sign_positive() {
        a
    } else {
        b
    }
}

/// The smaller of `a` and `b` as Dart's `min` has it: NaN if either is,
/// −0 below 0.
pub(crate) fn min(a: f64, b: f64) -> f64 {
    // parity: 9
    if a < b {
        a
    } else if a > b {
        b
    } else if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

/// `hz` as a MIDI note at A4 = 440 Hz, fractions included: where fitted
/// curves are read. Tontreffer's `noteOf`; the inverse of
/// [`crate::pitch::hz_of`].
pub(crate) fn note_of(hz: f64) -> f64 {
    // parity: 7
    f64::from(A4_KEY) + 12.0 * ln(hz / A4_HZ) / core::f64::consts::LN_2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, libm_matches};

    const MATH: &str = include_str!("../fixtures/math.txt");
    const VALUES: &str = include_str!("../fixtures/values.txt");

    /// As the libm the fixtures were recorded on (named in their header),
    /// within the cross-target tolerance.
    #[test]
    fn calls_as_dart() {
        let mut checked = 0;
        for line in fields(MATH) {
            let x = double(line[1]);
            let (got, want) = match line[0] {
                "sin" => (sin(x), line[2]),
                "cos" => (cos(x), line[2]),
                "tan" => (tan(x), line[2]),
                "asin" => (asin(x), line[2]),
                "acos" => (acos(x), line[2]),
                "atan" => (atan(x), line[2]),
                "exp" => (exp(x), line[2]),
                "log" => (ln(x), line[2]),
                "pow" => (pow(x, double(line[2])), line[3]),
                "atan2" => (atan2(x, double(line[2])), line[3]),
                other => panic!("unknown line {other}"),
            };
            let want = double(want);
            assert!(libm_matches(got, want), "{}: {got:e}", line.join(" "));
            checked += 1;
        }
        assert_eq!(checked, 297);
    }

    #[test]
    fn max_and_min_as_dart() {
        let nan = f64::NAN;
        for (a, b) in [(nan, 1.0), (1.0, nan), (0.0, nan), (nan, nan)] {
            assert!(max(a, b).is_nan() && min(a, b).is_nan(), "{a} {b}");
        }
        for (a, b) in [(0.0, -0.0), (-0.0, 0.0)] {
            assert_eq!(max(a, b).to_bits(), 0.0f64.to_bits());
            assert_eq!(min(a, b).to_bits(), (-0.0f64).to_bits());
        }
        assert_eq!((max(-1.0, 2.0), min(-1.0, 2.0)), (2.0, -1.0));
        assert_eq!((max(2.0, -1.0), min(2.0, -1.0)), (2.0, -1.0));
    }

    /// As `calls_as_dart`.
    #[test]
    fn notes_as_dart() {
        let mut checked = 0;
        for line in fields(VALUES).filter(|line| line[0] == "hz") {
            let hz = double(line[1]);
            let got = note_of(hz);
            assert!(libm_matches(got, double(line[3])), "{hz}: {got:e}");
            checked += 1;
        }
        assert_eq!(checked, 78 + 8);
    }
}
