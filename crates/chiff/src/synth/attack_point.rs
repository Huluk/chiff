//! When a note is heard to start: its attack point, the first moment its tone is
//! within 10 dB of the level it builds up to. Read off the curves the models
//! start their notes by, not off samples.

use core::f64::consts::PI;

use crate::math;
use crate::time::Micros;

/// The share of its full power a tone has at its attack point, −10 dB.
const HEARD: f64 = 0.1;

/// How finely a start is searched, in s.
const STEP: f64 = 1e-4;

/// Where a note of a run is heard: from the run's first sample, `at` its attack,
/// or, not `attacked`, where the pitch goes over into its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NoteStart {
    pub(crate) at: Micros,
    pub(crate) attacked: bool,
}

/// The attack point of a tone that rises along one raised cosine over `rise`.
pub(crate) fn of_rise(rise: Micros) -> Micros {
    let share = (1.0 - 2.0 * HEARD.sqrt()).acos() / PI;
    rise.times(share)
}

/// The attack point of a tone with `gain`, its amplitude against its full
/// one by the seconds since it starts; `latest` where it takes longer.
pub(crate) fn of_gain(gain: impl Fn(f64) -> f64, latest: Micros) -> Micros {
    of_partials(&[1.0], |_, seconds| gain(seconds), latest)
}

/// The attack point of a tone of partials of `amplitudes`, the one at n with
/// `gain(n, seconds)` of its own; `latest` where it takes longer.
pub(crate) fn of_partials(
    amplitudes: &[f64],
    gain: impl Fn(usize, f64) -> f64,
    latest: Micros,
) -> Micros {
    let full: f64 = amplitudes.iter().map(|a| a * a).sum();
    let latest = math::max(0.0, latest.0 as f64 / 1e6);
    let steps = (latest / STEP) as usize;
    let at = (0..=steps).map(|i| i as f64 * STEP).find(|&seconds| {
        let power: f64 = amplitudes
            .iter()
            .enumerate()
            .map(|(n, a)| (a * gain(n, seconds)).powi(2))
            .sum();
        power >= HEARD * full
    });
    Micros((at.unwrap_or(latest) * 1e6).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::rise;

    #[test]
    fn finds_where_a_raised_cosine_reaches_a_tenth_of_its_power() {
        let over = Micros(100_000);
        let at = of_rise(over);
        assert!((rise(at.0 as f64 / 1e5).powi(2) - 0.1).abs() < 1e-4);
        let searched = of_gain(|s| rise(math::min(1.0, s / 0.1)), over);
        assert!((searched.0 - at.0).abs() <= 100, "{searched:?} {at:?}");
    }

    #[test]
    fn follows_the_loud_partials() {
        let gain = |n: usize, s: f64| if s >= [0.01, 0.05][n] { 1.0 } else { 0.0 };
        let latest = Micros(80_000);
        assert_eq!(of_partials(&[1.0, 0.1], gain, latest), Micros(10_000));
        assert_eq!(of_partials(&[0.1, 1.0], gain, latest), Micros(50_000));
        assert_eq!(of_gain(|_| 0.0, latest), latest);
    }
}
