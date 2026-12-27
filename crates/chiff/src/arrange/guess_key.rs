//! The key of a melody, guessed: by how much each note is sung and by the last
//! one. Its tables are fitted, see `tuning/chords`; what tells Dorian from minor
//! and when a signature is not believed is set by hand.

use crate::Track;
use crate::arrange::bars::Bars;
use crate::arrange::chain::{OfKey, Tables};
use crate::arrange::error::{HandError, TuneError};
use crate::arrange::harmonize::tune_of;
use crate::arrange::harmony::{Key, Mode};
use crate::arrange::places::{Place, places};
use crate::arrange::tune::Tune;

/// [`guess_key()`](crate::arrange::guess_key()) by `tables`.
pub fn guess_key_by(tables: &Tables, track: &Track, bars: &Bars) -> Result<Key, HandError> {
    let places = places(&tune_of(track, bars)?);
    let sung = Sung::of(&places).ok_or(HandError::NoNotes)?;
    Ok(sung.likeliest(&tables.key))
}

/// A minor key is Dorian where the major sixth is sung this many times as long as
/// the minor one, or longer.
pub const DORIAN_SIXTH: f64 = 1.5;
/// And the minor seventh this many times as long as the major one, or longer: what
/// has the leading note is minor, its major sixth on the way there.
pub const DORIAN_SEVENTH: f64 = 1.0;
/// A signature without sharps or flats, which files give that know no key, is not
/// believed where the key guessed without it holds more of the time sung, by over
/// this share of it.
pub const NO_SIGNATURE: f64 = 0.01;

/// What a key on the first note of a tune of one note gains, or of one pitch
/// class; so that a single C is in C major. It fades to none at `FEW` notes, as
/// many tunes start on another degree.
pub const FIRST_NOTE: f64 = 3.0;
const FEW: usize = 6;

/// [`key()`](crate::arrange::key()) by `tables`, a tune of one note leaning to it
/// by `first_note`.
pub fn key_by(tables: &Tables, tune: &Tune, first_note: f64) -> Result<Option<Key>, TuneError> {
    tune.check()?;
    let Some(sung) = Sung::in_tune(tune, first_note) else {
        return Ok(None);
    };
    let mut guessed = sung.likeliest(&tables.key);
    let dorian = Key::new(guessed.tonic, Mode::Dorian);
    if guessed.mode == Mode::Minor && sung.is_dorian(dorian) {
        guessed = dorian;
    }
    let Some(signature) = tune.signature else {
        return Ok(Some(guessed));
    };
    // Each sharp is a fifth up.
    let major = (i32::from(signature) * 7).rem_euclid(12) as u8;
    let of_signature = Key::new(major, Mode::Major);
    if signature == 0 && sung.held(guessed) - sung.held(of_signature) > NO_SIGNATURE {
        return Ok(Some(guessed));
    }
    let dorian = Key::new((major + 2) % 12, Mode::Dorian);
    let keys = [of_signature, Key::new((major + 9) % 12, Mode::Minor)];
    let keys = keys
        .into_iter()
        .chain(sung.is_dorian(dorian).then_some(dorian));
    Ok(Some(sung.best(&tables.key, keys)))
}

/// What a melody sings.
pub struct Sung {
    /// Each pitch class's share of the time sung.
    pub shares: [f64; 12],
    /// The pitch class of its last note.
    pub last: u8,
    /// The pitch class of its first note and what a key on that gains.
    lean: (u8, f64),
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
            lean: (0, 0.0),
        })
    }

    /// By how long each note of `tune` is, wherever its bars are.
    fn in_tune(tune: &Tune, first_note: f64) -> Option<Sung> {
        let sung = || tune.notes.iter().filter(|note| note.length > 0);
        let (first, last) = (sung().next()?.key % 12, sung().next_back()?.key % 12);
        // One note again and again tells no more than one.
        let notes = if sung().all(|note| note.key % 12 == first) {
            1
        } else {
            sung().count()
        };
        let fades = FEW.saturating_sub(notes) as f64 / (FEW - 1) as f64;
        let mut lengths = [0; 12];
        for note in &tune.notes {
            lengths[usize::from(note.key % 12)] += note.length;
        }
        let all: i64 = lengths.iter().sum();
        Some(Sung {
            shares: lengths.map(|length| length as f64 / all as f64),
            last,
            lean: (first, first_note * fades),
        })
    }

    /// The likeliest key in major and minor.
    fn likeliest(&self, tables: &OfKey) -> Key {
        let of = |mode| (0..12).map(move |tonic| Key::new(tonic, mode));
        self.best(tables, of(Mode::Major).chain(of(Mode::Minor)))
    }

    /// The likeliest of `keys`, the first among equals.
    fn best(&self, tables: &OfKey, keys: impl Iterator<Item = Key>) -> Key {
        let mut best = (f64::NEG_INFINITY, Key::new(0, Mode::Major));
        for key in keys {
            let score = self.score(tables, key);
            if score > best.0 {
                best = (score, key);
            }
        }
        best.1
    }

    /// The share of the time sung that is on notes of the scale of `key`.
    fn held(&self, key: Key) -> f64 {
        let notes = self.shares.iter().zip(key.scale());
        notes
            .filter(|(_, holds)| *holds)
            .map(|(share, _)| share)
            .sum()
    }

    /// Whether what is sung on the tonic of `key` is Dorian rather than minor.
    fn is_dorian(&self, key: Key) -> bool {
        let share = |above: u8| self.shares[usize::from((key.tonic + above) % 12)];
        share(9) > 0.0
            && share(9) >= DORIAN_SIXTH * share(8)
            && share(10) >= DORIAN_SEVENTH * share(11)
    }

    /// Dorian by the table of minor, its sixths changed over.
    fn score(&self, tables: &OfKey, key: Key) -> f64 {
        let mode = usize::from(matches!(key.mode, Mode::Minor | Mode::Dorian));
        let above = |class: usize| match (class + 12 - usize::from(key.tonic)) % 12 {
            8 if key.mode == Mode::Dorian => 9,
            9 if key.mode == Mode::Dorian => 8,
            above => above,
        };
        let sounds = self.shares.iter().enumerate();
        let sounds = sounds.map(|(class, share)| share * tables.sounds[mode][above(class)]);
        let last = tables.last[mode][above(usize::from(self.last))];
        let (first, gain) = self.lean;
        let lean = if first == key.tonic { gain } else { 0.0 };
        sounds.sum::<f64>() + last + lean + if mode == 1 { tables.minor } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, melody, on, twinkle, up};
    use crate::arrange::{Chant, Metre, TuneNote, guess_key, key};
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

    /// Notes of `keys`, a quarter each.
    fn tune(keys: &[u8]) -> Tune {
        let notes = keys.iter().zip(0..);
        Tune::new(
            notes
                .map(|(&key, i)| TuneNote::new(key, 4 * i, 4))
                .collect(),
            4,
        )
    }

    const SCARBOROUGH_FAIR: [u8; 34] = [
        62, 62, 69, 69, 69, 64, 65, 64, 62, 69, 72, 74, 72, 69, 71, 67, 69, 74, 74, 74, 72, 69, 69,
        67, 65, 64, 62, 69, 67, 65, 64, 62, 60, 62,
    ];

    fn key_of(tune: &Tune) -> (u8, Mode) {
        let key = key(tune).unwrap().unwrap();
        (key.tonic, key.mode)
    }

    #[test]
    fn tells_dorian_from_minor() {
        for higher in 0..12 {
            let song = tune(&SCARBOROUGH_FAIR.map(|key| key + higher));
            assert_eq!(key_of(&song), ((2 + higher) % 12, Mode::Dorian));
        }
        // With as much of the minor sixth.
        let sixths = tune(&[&SCARBOROUGH_FAIR[..], &[70, 69, 62]].concat());
        assert_eq!(key_of(&sixths), (2, Mode::Minor));
        // With the leading note, the seventh below it gone.
        let leading = SCARBOROUGH_FAIR.map(|key| if key % 12 == 0 { key + 1 } else { key });
        assert_eq!(key_of(&tune(&leading)), (2, Mode::Minor));
    }

    #[test]
    fn leans_to_the_first_of_few_notes() {
        for up in 0..12 {
            for keys in [
                &[60][..],
                &[60; 2],
                &[60; 9],
                &[60, 72],
                &[60, 64],
                &[60, 62, 64],
            ] {
                let keys: Vec<u8> = keys.iter().map(|key| key + up).collect();
                assert_eq!(key_of(&tune(&keys)), (up, Mode::Major), "{keys:?}");
            }
            let minor = [60, 63, 67].map(|key| key + up);
            assert_eq!(key_of(&tune(&minor)), (up, Mode::Minor));
        }
        // An upbeat of a fourth, from the fifth.
        assert_eq!(key_of(&tune(&[55, 60, 60, 62, 64])), (0, Mode::Major));
        // Silent notes do not count.
        let mut silent = tune(&[60, 65, 68]);
        silent.notes[1].length = 0;
        silent.notes[2].length = 0;
        assert_eq!(key_of(&silent), (0, Mode::Major));
        // Within a signature: E flat major, C minor or F Dorian; F major or D minor.
        assert_eq!(key_of(&tune(&[60]).signature(-3)), (0, Mode::Minor));
        assert_eq!(key_of(&tune(&[60]).signature(-1)), (5, Mode::Major));
    }

    #[test]
    fn goes_by_the_lengths_and_not_by_the_bars() {
        let song = tune(&SCARBOROUGH_FAIR);
        let found = key(&song);
        let waltz = song.clone().metre(Metre::new(3, 4)).downbeat(8);
        assert_eq!(key(&waltz), found);
        assert_eq!(key(&song.chant(Chant::default())), found);
    }

    #[test]
    fn chooses_among_the_keys_of_a_signature() {
        // In C major, `up` semitones higher.
        let song = |up: u8| tune(&[64, 62, 60, 62, 64, 64, 64, 60].map(|key| key + up));
        for signature in -7..=7_i8 {
            let up = (i32::from(signature) * 7).rem_euclid(12) as u8;
            let song = song(up).signature(signature);
            assert_eq!(key_of(&song), (up, Mode::Major));
        }
        // One it would not guess: the signature is believed.
        assert_eq!(key_of(&song(0)), (0, Mode::Major));
        assert_eq!(key_of(&song(0).signature(-1)), (5, Mode::Major));
        let fair = tune(&SCARBOROUGH_FAIR);
        assert_eq!(key_of(&fair.clone().signature(0)), (2, Mode::Dorian));
        assert_eq!(key_of(&fair.signature(-1)), (2, Mode::Minor));
    }

    #[test]
    fn believes_no_signature_of_none_against_the_notes() {
        let scale = [69, 71, 73, 74, 76, 78, 80, 81];
        assert_eq!(key_of(&tune(&scale).signature(0)), (9, Mode::Major));
        // Another one is believed, however little it fits.
        let key = key_of(&tune(&scale).signature(-1));
        assert!(
            [(5, Mode::Major), (2, Mode::Minor)].contains(&key),
            "{key:?}"
        );
    }

    #[test]
    fn finds_no_key_without_a_note_and_refuses_a_bad_tune() {
        assert_eq!(key(&tune(&[]).signature(2)), Ok(None));
        let silent = Tune::new(vec![TuneNote::new(60, 0, 0)], 4);
        assert_eq!(key(&silent), Ok(None));
        for signature in [-8, 8] {
            let refused = Err(TuneError::Signature { signature });
            assert_eq!(key(&tune(&[60]).signature(signature)), refused);
            let chant = tune(&[60]).signature(signature).chant(Chant::default());
            assert_eq!(key(&chant), refused);
        }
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
