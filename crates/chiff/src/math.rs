//! What the models need beyond the standard library's functions.

use crate::pitch::{A4_HZ, A4_KEY};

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
    f64::from(A4_KEY) + 12.0 * (hz / A4_HZ).ln() / core::f64::consts::LN_2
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
