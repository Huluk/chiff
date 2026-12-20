//! Values fitted by note, as Tontreffer's `synth/curve.dart`.

use crate::math::{self, note_of};
use crate::time::Micros;

/// Values by MIDI note, interpolated geometrically between them.
pub(crate) type Curve = [(i32, f64)];

/// `curve` at `hz`, held beyond its ends. A curve's points are fitted
/// values over a frequency axis written as note numbers on the A4 = 440
/// Hz scale: an axis, not a tuning, so a caller's A4 does not enter, as
/// pitches arrive in Hz.
pub(crate) fn curve_at(curve: &Curve, hz: f64) -> f64 {
    let note = note_of(hz);
    let ((_, a), (_, b), t) = if curve.len() == 1 {
        (curve[0], curve[0], 0.0)
    } else {
        let mut i = 1;
        while i < curve.len() - 1 && f64::from(curve[i].0) < note {
            i += 1;
        }
        let (a, b) = (curve[i - 1], curve[i]);
        let t = (note - f64::from(a.0)) / f64::from(b.0 - a.0);
        (a, b, t.clamp(0.0, 1.0))
    };
    a * math::pow(b / a, t)
}

/// `curve` of milliseconds at `hz`, as a time.
pub(crate) fn duration_at(curve: &Curve, hz: f64) -> Micros {
    Micros((curve_at(curve, hz) * 1000.0).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_geometrically_between_points_and_holds_the_ends() {
        let curve: &Curve = &[(57, 1.0), (69, 4.0), (81, 8.0)];
        assert_eq!(curve_at(curve, 110.0), 1.0);
        assert_eq!(curve_at(curve, 220.0), 1.0);
        assert!((curve_at(curve, 311.126_983_722_080_9) - 2.0).abs() < 1e-12);
        assert_eq!(curve_at(curve, 440.0), 4.0);
        assert_eq!(curve_at(curve, 10_000.0), 8.0);
        assert_eq!(curve_at(&[(60, 3.0)], 50.0), 3.0);
        assert_eq!(duration_at(&[(60, 2.5)], 440.0), Micros(2500));
    }
}
