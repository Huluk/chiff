//! Accents by metric weight in a melody, as Tontreffer's `SequenceRequest`
//! applies them: louder on strong beats on the instruments that accent by
//! loudness, later on the downbeat on the harpsichord and the organ, held
//! shorter on weak beats on the harpsichord and the articulated organ. A
//! beat (weight 0.3) is no accent, nor is a note without a weight.

use crate::instrument::InstrumentKind;
use crate::math;
use crate::signal::from_db;
use crate::time::Micros;

/// The weight of a beat (Tontreffer's `MetricGrid.weightAt`).
const BEAT: f64 = 0.3;

/// The weight of a beat's first subdivision.
const OFFBEAT: f64 = 0.15;

/// The boost of a downbeat (weight 1), in dB.
const DOWNBEAT_DB: f64 = 2.0;

/// The cut of a beat's first subdivision, in dB.
const OFFBEAT_DB: f64 = -1.5;

/// The deepest cut, of the finer subdivisions, in dB.
const MIN_DB: f64 = -2.0;

/// The shortest a note sounds held short on a weak beat.
const MIN_HOLD: Micros = Micros(50_000);

/// The longest a downbeat starts late.
const MAX_DELAY: Micros = Micros(30_000);

/// The linear gain of a note of `weight` on `kind` (Tontreffer's
/// `accentGain`): +2 dB on the downbeat, 0 dB on a beat, −1.5 dB on its
/// first subdivision, down to −2 dB (at 0 too), by the log of the weight
/// between; 1 on the harpsichord and the organ, which accent by time.
pub(crate) fn gain(kind: InstrumentKind, weight: f64) -> f64 {
    if by_time(kind) {
        return 1.0;
    }
    if weight <= 0.0 {
        return from_db(MIN_DB);
    }
    let db = if weight >= BEAT {
        (DOWNBEAT_DB * math::ln(weight / BEAT) / math::ln(1.0 / BEAT)).clamp(0.0, DOWNBEAT_DB)
    } else {
        (OFFBEAT_DB * math::ln(weight / BEAT) / math::ln(OFFBEAT / BEAT)).clamp(MIN_DB, 0.0)
    };
    from_db(db)
}

/// Whether `kind` accents a melody by time rather than loudness
/// (Tontreffer's `AccentStyle.agogic`).
pub(crate) fn by_time(kind: InstrumentKind) -> bool {
    matches!(kind, InstrumentKind::Harpsichord | InstrumentKind::Organ)
}

/// How late a note `length` long of `weight` starts on an instrument
/// that accents by time, in a melody of more than one note or one after
/// a rest: a downbeat a sixth of its length, at most 30 ms (Tontreffer's
/// `_agogicDelay`).
pub(crate) fn delay(weight: f64, length: Micros) -> Micros {
    if weight < 1.0 {
        return Micros(0);
    }
    Micros((length.0 / 6).min(MAX_DELAY.0))
}

/// Where a note from `start`, `length` long, of `weight` stops on the
/// harpsichord, where it would stop at `stops` (Tontreffer's
/// `_agogicEnd`): the downbeat there; from weight 0.5 at its end at the
/// latest; below, held 82 % of its length on a beat, 65 %
/// on its first subdivision, 58 % finer, at least 50 ms; never past
/// `stops`.
pub(crate) fn stops(weight: f64, start: Micros, length: Micros, stops: Micros) -> Micros {
    if weight >= 1.0 {
        return stops;
    }
    let end = Micros(start.0.saturating_add(length.0));
    if weight >= 0.5 {
        return stops.min(end);
    }
    stops.min(Micros(start.0.saturating_add(hold(weight, length).0)))
}

/// How long a note `length` long of `weight` below 0.5 is held on an
/// instrument that accents by time (Tontreffer's `_agogicHold`): 82 % of
/// its length on a beat, 65 % on its first subdivision, 58 % finer, at
/// least 50 ms, never longer than it is.
pub(crate) fn hold(weight: f64, length: Micros) -> Micros {
    let share = if weight >= BEAT {
        0.82
    } else if weight >= OFFBEAT {
        0.65
    } else {
        0.58
    };
    let cut = Micros((length.0 as f64 * share).round() as i64);
    if cut > MIN_HOLD {
        cut
    } else {
        length.min(MIN_HOLD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tontreffer's values of `accentGain` at each weight of its grid, and
    /// with chords, where the app draws them towards a beat.
    #[test]
    fn accents_by_weight_as_tontreffer() {
        let cases = [
            (1.0, 2.0),
            (0.5, 0.848_566_715_013_11),
            (0.3, 0.0),
            (0.15, -1.5),
            (0.08, -2.0),
            (0.0, -2.0),
            (0.58, 1.095_117_143_037_717),
            (0.212, -0.751_347_353_899_022),
        ];
        for (weight, db) in cases {
            let got = gain(InstrumentKind::Flute, weight);
            assert!((got - from_db(db)).abs() < 1e-12, "{weight}: {got}");
        }
        assert_eq!(gain(InstrumentKind::Harpsichord, 1.0), 1.0);
        assert_eq!(gain(InstrumentKind::Organ, 1.0), 1.0);
    }

    /// Where a harpsichord note of 600 ms from 1 s stops, ringing on to
    /// 1.66 s as written, by its weight; and one of 60 ms.
    #[test]
    fn holds_weak_beats_short_on_the_harpsichord() {
        let cases = [
            (1.0, 600, 1660),
            (0.5, 600, 1600),
            (0.3, 600, 1492),
            (0.15, 600, 1390),
            (0.0, 600, 1348),
            (0.08, 60, 1050),
            (0.08, 40, 1040),
        ];
        for (weight, length, stop) in cases {
            let got = stops(
                weight,
                Micros::from_millis(1000),
                Micros::from_millis(length),
                Micros::from_millis(1000 + length + 60),
            );
            assert_eq!(got, Micros::from_millis(stop), "{weight} {length}");
        }
        assert_eq!(delay(1.0, Micros::from_millis(120)), Micros(20_000));
        assert_eq!(delay(1.0, Micros::from_millis(600)), Micros(30_000));
        assert_eq!(delay(0.5, Micros::from_millis(600)), Micros(0));
    }
}
