use core::fmt;
use core::num::TryFromIntError;
use core::time::Duration;

/// A time in whole microseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Micros(pub i64);

impl Micros {
    /// `ms` milliseconds, saturating at the ends of the range.
    pub fn from_millis(ms: i64) -> Micros {
        Micros(ms.saturating_mul(1000))
    }

    /// `s` seconds, rounded to the nearest microsecond (halves away from
    /// 0), saturating at the ends of the range; fails for NaN and the
    /// infinities.
    pub fn from_secs_f64(s: f64) -> Result<Micros, NotFinite> {
        if !s.is_finite() {
            return Err(NotFinite);
        }
        Ok(Micros((s * 1e6).round() as i64))
    }

    /// This time times `factor`, rounded to the nearest microsecond,
    /// saturating at the ends of the range; `Micros(0)` for a NaN product.
    pub(crate) fn times(self, factor: f64) -> Micros {
        Micros((self.0 as f64 * factor).round() as i64)
    }
}

/// A time given as NaN or an infinity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct NotFinite;

impl fmt::Display for NotFinite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("time is NaN or infinite")
    }
}

impl std::error::Error for NotFinite {}

/// Fails for a negative time.
impl TryFrom<Micros> for Duration {
    type Error = TryFromIntError;

    fn try_from(micros: Micros) -> Result<Duration, TryFromIntError> {
        Ok(Duration::from_micros(u64::try_from(micros.0)?))
    }
}

/// Drops the nanoseconds below a whole microsecond; fails above
/// `i64::MAX` microseconds.
impl TryFrom<Duration> for Micros {
    type Error = TryFromIntError;

    fn try_from(duration: Duration) -> Result<Micros, TryFromIntError> {
        Ok(Micros(i64::try_from(duration.as_micros())?))
    }
}

/// The samples in `length` at `rate`, truncated, saturating at the ends of
/// the range.
pub(crate) fn samples_for(length: Micros, rate: u32) -> i64 {
    let samples = i128::from(length.0) * i128::from(rate) / 1_000_000;
    samples.clamp(i64::MIN.into(), i64::MAX.into()) as i64
}

/// The sample `time` falls on at `rate`, truncated, 0 for a time before
/// 0: in wide arithmetic, so that it never wraps (below 2^61 for any
/// time).
pub(crate) fn sample_at(time: Micros, rate: u32) -> u64 {
    (i128::from(time.0.max(0)) * i128::from(rate) / 1_000_000) as u64
}

/// The sample `time` falls on at `rate`, also before 0: as many samples before
/// a time that 0 is moved on to as after it.
pub(crate) fn sample_from(time: Micros, rate: u32) -> i64 {
    let sample = (i128::from(time.0) * i128::from(rate)).div_euclid(1_000_000);
    sample.clamp(i64::MIN.into(), i64::MAX.into()) as i64
}

/// As [`sample_at`], before 0 too for a time before 0: what
/// [`samples_for`] gives where that does not wrap, `i64::MAX` at most.
pub(crate) fn signed_sample_at(time: Micros, rate: u32) -> i64 {
    let sample = i128::from(time.0) * i128::from(rate) / 1_000_000;
    sample.clamp(i64::MIN.into(), i64::MAX.into()) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, int};

    const TIME: &str = include_str!("../fixtures/time.txt");

    #[test]
    fn counts_and_scales_as_expected() {
        let mut checked = 0;
        for line in fields(TIME) {
            let micros = Micros(int(line[1]));
            let got = match line[0] {
                "samples" => samples_for(micros, int(line[2]) as u32),
                "times" => micros.times(double(line[2])).0,
                other => panic!("unknown line {other}"),
            };
            assert_eq!(got, int(line[3]), "{}", line.join(" "));
            checked += 1;
        }
        assert_eq!(checked, 14 * 5 + 15);
    }

    #[test]
    fn converts() {
        assert_eq!(Micros::from_millis(-3), Micros(-3000));
        assert_eq!(Micros::from_millis(i64::MAX), Micros(i64::MAX));
        assert_eq!(Micros::from_millis(i64::MIN), Micros(i64::MIN));
        assert_eq!(Micros::from_secs_f64(0.0000005), Ok(Micros(1)));
        assert_eq!(Micros::from_secs_f64(-0.0000005), Ok(Micros(-1)));
        assert_eq!(Micros::from_secs_f64(0.0000025), Ok(Micros(3)));
        assert_eq!(Micros::from_secs_f64(-0.0000025), Ok(Micros(-3)));
        assert_eq!(Micros::from_secs_f64(1e300), Ok(Micros(i64::MAX)));
        assert_eq!(Micros::from_secs_f64(-1e300), Ok(Micros(i64::MIN)));
        assert_eq!(Micros::from_secs_f64(f64::NAN), Err(NotFinite));
        assert_eq!(Micros::from_secs_f64(f64::INFINITY), Err(NotFinite));
        assert_eq!(Micros::from_secs_f64(f64::NEG_INFINITY), Err(NotFinite));
        assert_eq!(
            Duration::try_from(Micros(1_500_000)),
            Ok(Duration::from_millis(1500))
        );
        assert!(Duration::try_from(Micros(-1)).is_err());
        assert_eq!(Micros::try_from(Duration::from_nanos(2999)), Ok(Micros(2)));
        assert!(Micros::try_from(Duration::MAX).is_err());
    }
}
