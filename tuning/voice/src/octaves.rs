//! Octave errors of the detector on the choirs' notes, decided per note
//! as Tontreffer's `decide.rb` did: CSD's by its score, Cantoría's by its
//! pYIN pitch track.

use chiff_tune::measure::notes::Note;
use chiff_tune::{Error, Result};

/// What becomes of a note read an octave off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Octave {
    /// Measured again this many semitones (0, 12 or -12) from its pitch.
    Shift(i32),
    /// Left out: its pitch matches no octave of the reference.
    Drop,
}

/// The MIDI key of `hz`, fractional.
fn key(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Of the note's pitch and its octaves above and below, the one nearest
/// a key of the score (`note_ons`) within 2 s of the note's start, if
/// within a semitone of one; else no shift.
pub fn by_score(score: &[(f64, u8)], note: &Note) -> Octave {
    let near: Vec<f64> = score
        .iter()
        .filter(|(t, _)| (t - note.start).abs() <= 2.0)
        .map(|(_, k)| f64::from(*k))
        .collect();
    let distance = |m: f64| {
        near.iter()
            .map(|n| (n - m).abs())
            .fold(f64::INFINITY, f64::min)
    };
    let sung = key(note.f0);
    let best = [sung - 12.0, sung, sung + 12.0]
        .into_iter()
        .fold(None, |best: Option<f64>, m| match best {
            Some(b) if distance(b) <= distance(m) => Some(b),
            _ => Some(m),
        });
    match best {
        Some(b) if distance(b) <= 1.0 => Octave::Shift((b - sung).round() as i32),
        _ => Octave::Shift(0),
    }
}

/// The note against the median of a pitch track (`(seconds, Hz)`, voiced
/// where above 0) over the note but its first and last 60 ms: within 100
/// cents of the note's pitch, an octave above or below it, else dropped.
/// No shift where the track holds no voiced frame there.
pub fn by_track(track: &[(f64, f64)], note: &Note) -> Octave {
    let (from, to) = (note.start + 0.06, note.start + note.length - 0.06);
    let mut hz: Vec<f64> = track
        .iter()
        .filter(|(t, h)| *t >= from && *t <= to && *h > 0.0)
        .map(|(_, h)| *h)
        .collect();
    if hz.is_empty() {
        return Octave::Shift(0);
    }
    hz.sort_by(f64::total_cmp);
    let cents = chiff_tune::measure::cents(hz[hz.len() / 2], note.f0);
    [0, 12, -12]
        .into_iter()
        .find(|s| (cents - 100.0 * f64::from(*s)).abs() < 100.0)
        .map_or(Octave::Drop, Octave::Shift)
}

/// A pitch track as Cantoría gives it: lines `seconds,Hz,…`.
pub fn read_track(text: &str) -> Result<Vec<(f64, f64)>> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(n, line)| {
            let mut cells = line.split(',').map(|c| c.trim().parse::<f64>());
            match (cells.next(), cells.next()) {
                (Some(Ok(t)), Some(Ok(h))) => Ok((t, h)),
                _ => Err(Error::new(format!("line {}: not seconds,Hz", n + 1))),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f64, f0: f64) -> Note {
        Note {
            start,
            length: 1.0,
            f0,
            noise_db: 0.0,
            vibrato_rate: None,
            vibrato_cents: None,
            attack_ms: None,
            attack_slope_ms: None,
            vibrato_delay_ms: None,
            phrase_start: false,
            harmonics: Vec::new(),
        }
    }

    #[test]
    fn by_the_score_within_two_seconds_and_a_semitone() {
        let score = [(0.0, 57), (10.0, 45)];
        assert_eq!(by_score(&score, &note(1.0, 220.0)), Octave::Shift(0));
        assert_eq!(by_score(&score, &note(1.5, 440.0)), Octave::Shift(-12));
        assert_eq!(by_score(&score, &note(9.0, 220.0)), Octave::Shift(-12));
        assert_eq!(by_score(&score, &note(9.0, 55.0)), Octave::Shift(12));
        assert_eq!(by_score(&score, &note(1.0, 320.0)), Octave::Shift(0));
        assert_eq!(by_score(&score, &note(5.0, 440.0)), Octave::Shift(0));
    }

    #[test]
    fn by_the_track_or_dropped() {
        let track =
            read_track("0.0,-61.7,0.0\n0.5,440.0,0.9\n0.6,441.0,0.9\n0.7,439.0,0.9\n").unwrap();
        assert_eq!(by_track(&track, &note(0.0, 440.0)), Octave::Shift(0));
        assert_eq!(by_track(&track, &note(0.0, 220.0)), Octave::Shift(12));
        assert_eq!(by_track(&track, &note(0.0, 880.0)), Octave::Shift(-12));
        assert_eq!(by_track(&track, &note(0.0, 330.0)), Octave::Drop);
        assert_eq!(by_track(&track, &note(2.0, 330.0)), Octave::Shift(0));
        assert!(read_track("time,hz\n").is_err());
    }
}
