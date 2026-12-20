//! Levels, as Tontreffer's `signal/math.dart`.

use crate::math;

/// The level factor for `db` decibels.
pub(crate) fn from_db(db: f64) -> f64 {
    math::pow(10.0, db / 20.0)
}

/// `amplitude` in dB, negative infinity at 0.
pub(crate) fn amplitude_db(amplitude: f64) -> f64 {
    if amplitude == 0.0 {
        f64::NEG_INFINITY
    } else {
        // parity: 7
        20.0 * math::ln(amplitude) / core::f64::consts::LN_10
    }
}

/// `power` in dB, negative infinity at or below 0.
pub(crate) fn power_db(power: f64) -> f64 {
    let p = math::max(power, 0.0);
    if p <= 0.0 {
        f64::NEG_INFINITY
    } else {
        // parity: 7
        10.0 * math::ln(p) / core::f64::consts::LN_10
    }
}

/// Root mean square of the first `count` of `values` (all if fewer),
/// NaN for none. The harp passes all of `values`.
pub(crate) fn rms_of(values: &[f64], count: usize) -> f64 {
    let n = count.min(values.len());
    let mut sum = 0.0;
    for &value in &values[..n] {
        sum += value * value;
    }
    math::sqrt(sum / n as f64)
}

/// The largest magnitude in `values`, 0 if empty.
pub(crate) fn peak_of<T: Copy + Into<f64>>(values: &[T]) -> f64 {
    let mut max = 0.0;
    for &value in values {
        let v = value.into().abs();
        if v > max {
            max = v;
        }
    }
    max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_levels() {
        assert_eq!(from_db(20.0), 10.0);
        assert_eq!(power_db(100.0), 20.0);
        assert_eq!(power_db(0.0), f64::NEG_INFINITY);
        assert_eq!(power_db(-1.0), f64::NEG_INFINITY);
        assert_eq!(peak_of::<f64>(&[]), 0.0);
        assert_eq!(peak_of(&[0.5f32, -0.75, 0.25]), 0.75);
    }

    #[test]
    fn takes_the_rms_of_the_first_values() {
        assert_eq!(rms_of(&[3.0, 4.0, 100.0], 2), 12.5f64.sqrt());
        assert_eq!(rms_of(&[3.0, 4.0], 5), 12.5f64.sqrt());
        assert!(rms_of(&[1.0], 0).is_nan());
    }
}
