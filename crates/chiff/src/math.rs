//! The libm functions the models call, one wrapper each, as Dart's
//! `dart:math` calls the platform's libm. Arguments pass through
//! `black_box`, so the compiler can neither fold a call on constants nor
//! rewrite it into another function (`pow(2, x)` into `exp2(x)`): either
//! could change the last bit against Dart.

// parity: 2
use core::hint::black_box;

use crate::pitch::{A4_HZ, A4_KEY};

pub(crate) fn sin(x: f64) -> f64 {
    black_box(x).sin()
}

pub(crate) fn cos(x: f64) -> f64 {
    black_box(x).cos()
}

pub(crate) fn tan(x: f64) -> f64 {
    black_box(x).tan()
}

pub(crate) fn asin(x: f64) -> f64 {
    black_box(x).asin()
}

pub(crate) fn acos(x: f64) -> f64 {
    black_box(x).acos()
}

pub(crate) fn atan(x: f64) -> f64 {
    black_box(x).atan()
}

pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    black_box(y).atan2(black_box(x))
}

pub(crate) fn exp(x: f64) -> f64 {
    black_box(x).exp()
}

/// The natural logarithm, Dart's `log`.
pub(crate) fn ln(x: f64) -> f64 {
    black_box(x).ln()
}

/// Dart's `pow` on doubles as the Dart VM computes it: the cases its
/// compiler checks before calling libm's `pow` (`InvokeDoublePow` in
/// runtime/vm/compiler/backend/il_arm64.cc, Dart SDK 3.14.3), the same in
/// JIT and AOT code.
pub(crate) fn pow(x: f64, y: f64) -> f64 {
    // parity: 1
    let (x, y) = (black_box(x), black_box(y));
    if y == 0.0 {
        return 1.0;
    }
    if y == 1.0 {
        return x;
    }
    if y == 2.0 {
        return x * x;
    }
    if y == 3.0 {
        return x * x * x;
    }
    if x == 1.0 {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x != f64::NEG_INFINITY && y == 0.5 {
        if x == 0.0 {
            return 0.0;
        }
        return x.sqrt();
    }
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

    // parity: 2
    /// Constant operands where the fixtures have them, as a model writes
    /// `pow(2.0, x)`: what the compiler would rewrite.
    fn pow_literal(x: f64, y: f64) -> f64 {
        match (x, y) {
            (2.0, _) => pow(2.0, y),
            (10.0, _) => pow(10.0, y),
            (_, 0.5) => pow(x, 0.5),
            (_, 2.0) => pow(x, 2.0),
            (_, -1.0) => pow(x, -1.0),
            _ => pow(x, y),
        }
    }

    /// As the libm the fixtures were recorded on (named in their header):
    /// bit for bit there, within the cross-target tolerance elsewhere.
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
                "pow" => (pow_literal(x, double(line[2])), line[3]),
                "atan2" => (atan2(x, double(line[2])), line[3]),
                other => panic!("unknown line {other}"),
            };
            let want = double(want);
            assert!(libm_matches(got, want), "{}: {got:e}", line.join(" "));
            checked += 1;
        }
        assert_eq!(checked, 363);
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
