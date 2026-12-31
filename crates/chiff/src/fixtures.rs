//! Reading the fixtures: the values tests expect, too many to write into
//! the tests.

use crate::{
    Error, Event, Instrument, Join, Micros, Pitch, Samples, Session, Style, Track, TrackNote,
};

/// A melody of `notes`, each a MIDI key, parts of one included, its start and its
/// length in ms and how it is joined.
pub(crate) fn melody(instrument: &Instrument, notes: &[(f64, i64, i64, Join)]) -> Track {
    let note = |&(at, start, length, join): &(f64, i64, i64, Join)| {
        let key = at.round().clamp(0.0, 127.0);
        let pitch = Pitch::Exact {
            key: key as u8,
            cents: (at - key) * 100.0,
        };
        let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
        Event::Note(TrackNote::new(pitch, start, length).join(join))
    };
    let notes = notes.iter().map(note).collect();
    Track::new(instrument.clone(), Style::Melody, notes)
}

pub(crate) fn play(track: &Track, rate: u32) -> Result<Samples, Error> {
    Session::new(rate)?.render(track)
}

/// The fields of each line of `text`, without comments and blank lines.
pub(crate) fn fields(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split(' ').collect())
}

pub(crate) fn int(field: &str) -> i64 {
    field
        .parse()
        .unwrap_or_else(|_| panic!("not an int: {field}"))
}

/// A double written as its IEEE 754 bits in hex.
pub(crate) fn double(field: &str) -> f64 {
    let bits = u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("not hex: {field}"));
    f64::from_bits(bits)
}

/// Whether `got` is `want` within 2^-20 of it, relative: the results of
/// libm differ by the platform. NaN and the infinities match by class.
pub(crate) fn near(got: f64, want: f64) -> bool {
    within(got, want, want.abs() * TOLERANCE)
}

/// Whether `got` is at most `bound` from `want`.
fn within(got: f64, want: f64, bound: f64) -> bool {
    if got.is_nan() || want.is_nan() {
        return got.is_nan() && want.is_nan();
    }
    if got.is_infinite() || want.is_infinite() {
        return got == want;
    }
    (got - want).abs() <= bound
}

const TOLERANCE: f64 = 1.0 / (1u64 << 20) as f64;

/// An f32 written as its bits in hex.
fn sample(field: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(field, 16).unwrap_or_else(|_| panic!("not hex: {field}")))
}

/// How the samples `got` differ from those of `want`, if they do: each
/// within 2^-20 (−120 dBFS), chiff's promise across targets
/// (doc/concepts.md).
pub(crate) fn sound_miss(got: &[f32], want: &[&str]) -> Option<String> {
    if got.len() != want.len() {
        return Some(format!("{} samples, not {}", got.len(), want.len()));
    }
    got.iter().zip(want).enumerate().find_map(|(i, (&g, w))| {
        let w = sample(w);
        (!within(f64::from(g), f64::from(w), TOLERANCE))
            .then(|| format!("sample {i}: {g} against {w}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_tolerance() {
        let want = 3.0;
        let relative = |got: f64, want: f64| within(got, want, want.abs() * TOLERANCE);
        assert!(relative(want, want));
        assert!(relative(want * (1.0 + TOLERANCE), want));
        assert!(relative(want * (1.0 - TOLERANCE), want));
        assert!(!relative(want * (1.0 + 2.0 * TOLERANCE), want));
        assert!(!relative(-want, want));
        assert!(relative(-0.0, 0.0));
        assert!(!relative(f64::MIN_POSITIVE, 0.0));
        assert!(relative(f64::NAN, -f64::NAN));
        assert!(!relative(f64::NAN, want));
        assert!(!relative(want, f64::NAN));
        assert!(relative(f64::INFINITY, f64::INFINITY));
        assert!(!relative(f64::NEG_INFINITY, f64::INFINITY));
        assert!(!relative(f64::MAX, f64::INFINITY));
        let absolute = |got: f64, want: f64| within(got, want, TOLERANCE);
        assert!(absolute(TOLERANCE, 0.0));
        assert!(absolute(0.5 - TOLERANCE, 0.5));
        assert!(!absolute(2.0 * TOLERANCE, 0.0));
    }
}
