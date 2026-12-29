//! Values fitted by note.

use crate::math::note_of;
use crate::signal::from_db;
use crate::time::Micros;

/// Values by MIDI note, interpolated geometrically between them.
pub(crate) type Curve = [(i32, f64)];

/// `curve` at `hz`, held beyond its ends. A curve's points are fitted
/// values over a frequency axis written as note numbers on the A4 = 440
/// Hz scale: an axis, not a tuning, so a caller's A4 does not enter, as
/// pitches arrive in Hz.
pub(crate) fn curve_at(curve: &Curve, hz: f64) -> f64 {
    let (&(_, a), &(_, b), t) = around(curve, |&(note, _)| note, note_of(hz));
    a * (b / a).powf(t)
}

/// `curve`, of values such as dB that may be 0, at `note`, interpolated evenly
/// and held beyond its ends.
pub(crate) fn value_at(curve: &Curve, note: f64) -> f64 {
    let (&(_, a), &(_, b), t) = around(curve, |&(note, _)| note, note);
    a + (b - a) * t
}

/// Levels of harmonics in dB by MIDI note, harmonic n at `db[n - 1]`.
/// Harmonics missing from a row count as [`SILENT`] dB.
pub(crate) type HarmonicCurve = [(i32, &'static [f64])];

/// Harmonics at or below this level in dB are left out.
pub(crate) const SILENT: f64 = -60.0;

/// Amplitudes of the harmonics of `curve` at `hz`, interpolated in dB and
/// held beyond its ends.
pub(crate) fn harmonic_curve_at(curve: &HarmonicCurve, hz: f64) -> Vec<f64> {
    let (&(_, a), &(_, b), t) = around(curve, |&(note, _)| note, note_of(hz));
    let at = |db: &[f64], n: usize| db.get(n).copied().unwrap_or(SILENT);
    (0..a.len().max(b.len()))
        .map(|n| {
            let db = at(a, n) + (at(b, n) - at(a, n)) * t;
            if db <= SILENT { 0.0 } else { from_db(db) }
        })
        .collect()
}

/// The points of `curve` around `note` and how far it lies from the first
/// towards the second, from 0 to 1.
pub(crate) fn around<T>(curve: &[T], note_at: impl Fn(&T) -> i32, note: f64) -> (&T, &T, f64) {
    if curve.len() == 1 {
        return (&curve[0], &curve[0], 0.0);
    }
    let mut i = 1;
    while i < curve.len() - 1 && f64::from(note_at(&curve[i])) < note {
        i += 1;
    }
    let (a, b) = (&curve[i - 1], &curve[i]);
    let t = (note - f64::from(note_at(a))) / f64::from(note_at(b) - note_at(a));
    (a, b, t.clamp(0.0, 1.0))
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
