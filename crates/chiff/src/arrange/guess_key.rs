//! The key of a melody, guessed: by how much each note is sung and by the last
//! one. Its tables are fitted, see `tuning/chords`.

use crate::Track;

use crate::arrange::bars::Bars;
use crate::arrange::chain::{OfKey, Tables};
use crate::arrange::chord_tables::TABLES;
use crate::arrange::hands::HandError;
use crate::arrange::harmonize::tune_of;
use crate::arrange::harmony::{Key, Mode};
use crate::arrange::places::{Place, places};

/// The likeliest key of the melody of `track` in `bars`, major or minor, for
/// [`harmonize()`](crate::arrange::harmonize()) where the caller does not know it, which
/// reads the melody in the same way.
///
/// It is one for the whole track. Dorian and Mixolydian are never guessed: a
/// tune in them gets a major or minor key. The same track and bars give the
/// same key.
pub fn guess_key(track: &Track, bars: &Bars) -> Result<Key, HandError> {
    guess_key_by(&TABLES, track, bars)
}

/// [`guess_key()`] by `tables`.
pub fn guess_key_by(tables: &Tables, track: &Track, bars: &Bars) -> Result<Key, HandError> {
    let places = places(&tune_of(track, bars)?);
    let sung = Sung::of(&places).ok_or(HandError::NoNotes)?;
    let mut best = (f64::NEG_INFINITY, Key::new(0, Mode::Major));
    for mode in [Mode::Major, Mode::Minor] {
        for tonic in 0..12 {
            let key = Key::new(tonic, mode);
            let score = sung.score(&tables.key, key);
            if score > best.0 {
                best = (score, key);
            }
        }
    }
    Ok(best.1)
}

/// What a melody sings.
pub struct Sung {
    /// Each pitch class's share of the time sung.
    pub shares: [f64; 12],
    /// The pitch class of its last note.
    pub last: u8,
}

impl Sung {
    pub fn of(places: &[Place]) -> Option<Sung> {
        let last = places.iter().rev().find_map(|place| place.last)?;
        let sum = |class: usize| places.iter().map(|place| place.sounds[class]).sum::<f64>();
        let sums: [f64; 12] = std::array::from_fn(sum);
        let all: f64 = sums.iter().sum();
        Some(Sung {
            shares: sums.map(|sum| sum / all),
            last,
        })
    }

    fn score(&self, tables: &OfKey, key: Key) -> f64 {
        let mode = usize::from(key.mode == Mode::Minor);
        let above = |class: usize| (class + 12 - usize::from(key.tonic)) % 12;
        let sounds = self.shares.iter().enumerate();
        let sounds = sounds.map(|(class, share)| share * tables.sounds[mode][above(class)]);
        let last = tables.last[mode][above(usize::from(self.last))];
        sounds.sum::<f64>() + last + if mode == 1 { tables.minor } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, melody, on, twinkle, up};
    use crate::{Flute, Instrument, Micros};

    #[test]
    fn guesses_the_key_of_a_tune() {
        for higher in 0..12 {
            let key = guess_key(&up(twinkle(), higher), &bars(4, 4));
            assert_eq!(key, Ok(Key::new(higher, Mode::Major)));
        }
        let minor = melody(&[
            (69, 2),
            (72, 1),
            (71, 1),
            (69, 1),
            (68, 1),
            (71, 1),
            (76, 1),
            (72, 1),
            (71, 1),
            (69, 2),
        ]);
        let flute = on(Instrument::Flute(Flute::default()), minor);
        assert_eq!(guess_key(&flute, &bars(4, 3)), Ok(Key::new(9, Mode::Minor)));
    }

    #[test]
    fn refuses_what_has_no_key() {
        let none = guess_key(&melody(&[]), &bars(4, 4));
        assert_eq!(none, Err(HandError::NoNotes));
        let late = Bars::new(vec![Micros(90_000_000), Micros(92_000_000)], 4);
        assert_eq!(guess_key(&twinkle(), &late), Err(HandError::NoNotes));
        assert_eq!(guess_key(&twinkle(), &bars(4, 0)), Err(HandError::Bars));
    }
}
