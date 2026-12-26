//! Chords for a tune in a key given: by tables fitted to songs (see [`crate::arrange::chain`]),
//! those of Dorian and Mixolydian with weights set by ear, and those under a chant
//! by ear alone.

use crate::arrange::chain::{Chain, Choice as Link, KINDS, Tables};
use crate::arrange::chord_tables::TABLES;
use crate::arrange::harmony::{Chord, ChordKind, Key, Mode};
use crate::arrange::metre::lasting;
use crate::arrange::places::{Place, places};
use crate::arrange::tune::{Tune, TuneError, TuneNote};

/// Chords to accompany `tune` in `key`, each from its tick until the next
/// one's: what a [`Harmony`](crate::arrange::Harmony) takes, once its ticks are times.
/// For a track [`harmonize()`](crate::arrange::harmonize()) does both.
///
/// Each bar has one chord, or one for each half in 4/4, 2/2, 6/8 and the like; one
/// that goes on is not repeated. An upbeat of at most half a bar has none. In major
/// and minor the chords are major and minor triads, few of them outside the key,
/// some diminished ones, and dominants with a seventh where it is sung; in Dorian
/// and Mixolydian six triads of the mode. Phrases are not looked at but in chant.
///
/// A [`Chant`](crate::arrange::Chant) has few chords, after the accompaniments of the Solesmes
/// tradition: they change where a neume starts, rather at the start of a phrase,
/// and the other notes pass. In minor it has none of the raised seventh.
///
/// The same tune and key give the same chords; a tune without notes has none. One
/// that is not as [`Tune`] says is refused.
pub fn chords(tune: &Tune, key: Key) -> Result<Vec<(i64, Chord)>, TuneError> {
    chords_by(&TABLES, tune, key)
}

/// [`chords()`] by `tables`.
pub fn chords_by(tables: &Tables, tune: &Tune, key: Key) -> Result<Vec<(i64, Chord)>, TuneError> {
    tune.check()?;
    Ok(match &tune.chant {
        _ if tune.notes.is_empty() => Vec::new(),
        Some(chant) => under_chant(&tune.notes, tune.quarter, key, chant.neumes.as_deref()),
        None => in_bars(tables, &places(tune), key),
    })
}

/// What a chord on the tonic gains at the start and at the end of a tune in Dorian
/// and Mixolydian, by ear.
const FIRST: f64 = 0.25;
const LAST: f64 = 0.35;

/// The chain of the chords of `key` by the weights set by ear, each counting
/// `tables.by_ear`, and those chords.
pub fn chain_by_ear(tables: &Tables, places: &[Place], key: Key) -> (Vec<Link>, Chain) {
    let mut by_ear = choices(key);
    by_ear.dedup_by_key(|choice| choice.degree);
    let link = |choice: &Choice| {
        let tonic = if choice.degree == 1 {
            tables.by_ear
        } else {
            0.0
        };
        let quality = choice.chord.kind.quality();
        let kind = KINDS
            .iter()
            .position(|kind| kind.quality()[..3] == quality[..3]);
        Link {
            root: choice.chord.root,
            kind: kind.unwrap_or(0),
            often: tables.by_ear * choice.prior,
            first: FIRST * tonic,
            last: LAST * tonic,
            notes: [0.0; 12],
        }
    };
    let links: Vec<Link> = by_ear.iter().map(link).collect();
    let choice = |link: &Link| by_ear.iter().find(|choice| choice.chord.root == link.root);
    let step = |half, from: &Link, to: &Link| {
        // Within a bar a chord stays as much rather as in major and minor.
        let stays = if from.root == to.root {
            tables.step(half, from, to) - tables.step(0, from, to)
        } else {
            0.0
        };
        let pair = choice(from).zip(choice(to));
        stays + pair.map_or(0.0, |(from, to)| tables.by_ear * step(from, to, key.mode))
    };
    let chain = Chain::new(tables, places, &links, step);
    (links, chain)
}

fn in_bars(tables: &Tables, places: &[Place], key: Key) -> Vec<(i64, Chord)> {
    let of_mode = match key.mode {
        Mode::Major => Some(&tables.major),
        Mode::Minor => Some(&tables.minor),
        Mode::Dorian | Mode::Mixolydian => None,
    };
    let (links, chain) = match of_mode {
        Some(of_mode) => {
            let links = of_mode.choices(key.tonic % 12);
            let chain = Chain::new(tables, places, &links, |half, from, to| {
                tables.step(half, from, to)
            });
            (links, chain)
        }
        None => chain_by_ear(tables, places, key),
    };
    let found: Vec<Link> = chain.likeliest().into_iter().map(|i| links[i]).collect();
    let chord = |at: usize| {
        let Link { root, kind, .. } = found[at];
        let next = found[at..].iter().find(|link| link.root != root);
        let leads =
            root == (key.tonic % 12 + 7) % 12 || next.is_some_and(|n| n.root == (root + 5) % 12);
        let sung = places[at].sounds[usize::from((root + 10) % 12)] > 0.0;
        let seventh = of_mode.is_some() && kind == 0 && leads && sung;
        Chord::new(
            root,
            if seventh {
                ChordKind::Seventh
            } else {
                KINDS[kind]
            },
        )
    };
    let starts = places.iter().map(|place| place.start);
    changes(starts, (0..places.len()).map(chord).collect())
}
/// A chord to choose.
#[derive(Clone, Copy, PartialEq)]
struct Choice {
    degree: u8,
    chord: Chord,
    /// How much it is preferred to others that fit as well.
    prior: f64,
}

/// The chords of `key`, its main ones first.
fn choices(key: Key) -> Vec<Choice> {
    use ChordKind::{Major, Minor, Seventh};
    // The degree, its semitones above the tonic, the kind and the prior.
    let of_mode: &[(u8, u8, ChordKind, f64)] = match key.mode {
        Mode::Major => &[
            (1, 0, Major, 0.12),
            (4, 5, Major, 0.06),
            (5, 7, Major, 0.07),
            (5, 7, Seventh, 0.05),
            (6, 9, Minor, 0.0),
            (2, 2, Minor, 0.0),
        ],
        Mode::Minor => &[
            (1, 0, Minor, 0.12),
            (4, 5, Minor, 0.06),
            (5, 7, Seventh, 0.07),
            (5, 7, Major, 0.05),
            (3, 3, Major, 0.04),
            (7, 10, Major, 0.04),
            (6, 8, Major, 0.02),
        ],
        Mode::Dorian => &[
            (1, 0, Minor, 0.12),
            (4, 5, Major, 0.06),
            (7, 10, Major, 0.07),
            (3, 3, Major, 0.05),
            (5, 7, Minor, 0.02),
            (2, 2, Minor, 0.0),
        ],
        // By ear, as its steps from chord to chord.
        Mode::Mixolydian => &[
            (1, 0, Major, 0.12),
            (7, 10, Major, 0.07),
            (4, 5, Major, 0.06),
            (5, 7, Minor, 0.02),
            (2, 2, Minor, 0.0),
            (6, 9, Minor, 0.0),
        ],
    };
    let choice = |&(degree, above, kind, prior): &(u8, u8, ChordKind, f64)| Choice {
        degree,
        chord: Chord::new((key.tonic % 12 + above) % 12, kind),
        prior,
    };
    of_mode.iter().map(choice).collect()
}

/// How well `to` follows `from`.
fn step(from: &Choice, to: &Choice, mode: Mode) -> f64 {
    if from == to {
        return 0.18;
    }
    if from.degree == to.degree {
        return 0.08;
    }
    let degrees = (from.degree, to.degree);
    match mode {
        Mode::Major => match degrees {
            (5, 1) => 0.16,
            (4, 5) => 0.14,
            (2, 5) => 0.12,
            (4, 1) | (1, 4) | (1, 5) => 0.10,
            (6, 4) | (6, 2) => 0.08,
            (1, 6) => 0.06,
            (5, 4) => -0.08,
            _ => 0.0,
        },
        Mode::Minor => match degrees {
            (5, 1) => 0.16,
            (4, 5) => 0.14,
            (3, 7) | (7, 1) => 0.12,
            (4, 1) | (1, 4) | (1, 5) | (6, 7) | (7, 3) => 0.10,
            (1, 3) => 0.08,
            (5, 4) => -0.06,
            _ => 0.0,
        },
        Mode::Dorian => match degrees {
            (7, 1) => 0.16,
            (4, 1) | (1, 7) | (1, 4) => 0.12,
            (3, 1) | (3, 7) | (4, 7) => 0.10,
            (7, 3) | (1, 3) => 0.08,
            _ => 0.0,
        },
        Mode::Mixolydian => match degrees {
            (7, 1) => 0.16,
            (4, 1) | (1, 7) | (1, 4) => 0.12,
            (7, 4) => 0.10,
            (4, 7) => 0.08,
            (1, 5) | (5, 4) | (6, 4) | (2, 7) => 0.06,
            _ => 0.0,
        },
    }
}

/// Whether `chord` holds the pitch class of `key`, else how much that note speaks
/// against it: more a semitone from one of its own.
fn holds(chord: Chord, key: u8) -> Result<(), f64> {
    let above = (key % 12 + 12 - chord.root) % 12;
    let steps = chord.kind.quality().map(|step| step % 12);
    if steps.contains(&above) {
        return Ok(());
    }
    let close = |step: u8| matches!((above + 12 - step) % 12, 1 | 11);
    Err(if steps.into_iter().any(close) {
        0.45
    } else {
        0.15
    })
}

/// What a change of chord costs under a chant, within a phrase and at the start
/// of one, where a quarter note its chord holds counts 1: by ear.
const CHANGE: f64 = 0.9;
const CHANGE_OF_PHRASE: f64 = 0.4;

/// What a chord gains that holds the last note of a phrase.
const CLOSE: f64 = 0.5;

fn under_chant(
    notes: &[TuneNote],
    quarter: i64,
    key: Key,
    neumes: Option<&[i64]>,
) -> Vec<(i64, Chord)> {
    let mut choices = choices(key);
    if key.mode == Mode::Minor {
        choices.retain(|choice| choice.degree != 5);
    }
    let neumes = neumes.map(|starts| {
        let mut starts = starts.to_vec();
        starts.sort_unstable();
        starts
    });
    let last = notes.len() - 1;
    let notes: Vec<ChantNote> = notes
        .iter()
        .enumerate()
        .map(|(i, note)| ChantNote {
            note: *note,
            ends_phrase: note.phrase_end || i == last,
            opens_phrase: i > 0 && notes[i - 1].phrase_end,
            opens_neume: neumes
                .as_ref()
                .is_none_or(|starts| starts.binary_search(&note.start).is_ok()),
        })
        .collect();
    let fits = |at: &ChantNote, choice: &Choice| {
        let held = holds(choice.chord, at.note.key);
        let sound = held.map_or_else(|clash| -clash, |()| 1.0) + choice.prior;
        let close = held.is_ok() && at.ends_phrase;
        lasting(at.note.length, quarter) * sound + if close { CLOSE } else { 0.0 }
    };
    let follows = |at: &ChantNote, from: &Choice, to: &Choice| {
        if from == to {
            0.0
        } else if !at.opens_neume {
            f64::NEG_INFINITY
        } else {
            let cost = if at.opens_phrase {
                CHANGE_OF_PHRASE
            } else {
                CHANGE
            };
            step(from, to, key.mode) - cost
        }
    };
    let path = best_path(&notes, &choices, fits, follows);
    changes(notes.iter().map(|at| at.note.start), path)
}

struct ChantNote {
    note: TuneNote,
    ends_phrase: bool,
    opens_phrase: bool,
    opens_neume: bool,
}

/// The chord of each of `places` that together fit and follow each other best;
/// the first of `choices` among equals.
fn best_path<P>(
    places: &[P],
    choices: &[Choice],
    fits: impl Fn(&P, &Choice) -> f64,
    follows: impl Fn(&P, &Choice, &Choice) -> f64,
) -> Vec<Chord> {
    // The best score of a path to each choice, and the choice before it.
    let first_best = |scores: &mut dyn Iterator<Item = f64>| {
        scores
            .enumerate()
            .fold((0, f64::NEG_INFINITY), |best, (i, score)| {
                if score > best.1 { (i, score) } else { best }
            })
    };
    let Some((first, others)) = places.split_first() else {
        return Vec::new();
    };
    let mut scores: Vec<f64> = choices.iter().map(|choice| fits(first, choice)).collect();
    let mut before = Vec::with_capacity(others.len());
    for place in others {
        let (froms, reached): (Vec<usize>, Vec<f64>) = choices
            .iter()
            .map(|to| {
                let fit = fits(place, to);
                let paths = scores.iter().zip(choices);
                first_best(&mut paths.map(|(score, from)| score + follows(place, from, to) + fit))
            })
            .unzip();
        scores = reached;
        before.push(froms);
    }
    let mut at = first_best(&mut scores.into_iter()).0;
    let mut path = vec![choices[at].chord];
    for froms in before.iter().rev() {
        at = froms[at];
        path.push(choices[at].chord);
    }
    path.reverse();
    path
}

/// The chords of `path` where they change, with their starts.
fn changes(starts: impl Iterator<Item = i64>, path: Vec<Chord>) -> Vec<(i64, Chord)> {
    let mut changes: Vec<(i64, Chord)> = starts.zip(path).collect();
    changes.dedup_by_key(|change| change.1);
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::metre::Metre;
    use crate::arrange::tune::Chant;

    const Q: i64 = 480;

    /// Notes one after another, each with its length in ticks.
    fn tune(notes: &[(u8, i64)]) -> Tune {
        let mut at = 0;
        let notes = notes.iter().map(|&(key, length)| {
            let start = at;
            at += length;
            TuneNote::new(key, start, length)
        });
        Tune::new(notes.collect(), Q)
    }

    fn quarters(keys: &[u8]) -> Tune {
        tune(&keys.iter().map(|&key| (key, Q)).collect::<Vec<_>>())
    }

    /// Each chord as its beat, its root and its kind.
    fn found(tune: &Tune, tonic: u8, mode: Mode) -> Vec<(i64, u8, ChordKind)> {
        let chords = chords(tune, Key::new(tonic, mode)).unwrap();
        let read = |(tick, chord): (i64, Chord)| (tick / Q, chord.root, chord.kind);
        chords.into_iter().map(read).collect()
    }

    const MAJOR: ChordKind = ChordKind::Major;
    const MINOR: ChordKind = ChordKind::Minor;

    #[test]
    fn changes_at_the_half_bar_where_that_fits_better() {
        let e = Q / 2;
        let song = tune(&[
            (60, e),
            (64, e),
            (67, e),
            (64, e),
            (62, e),
            (59, e),
            (55, e),
            (59, e),
            (60, 4 * Q),
        ]);
        assert_eq!(
            found(&song, 0, Mode::Major),
            [(0, 0, MAJOR), (2, 7, MAJOR), (4, 0, MAJOR)]
        );
    }

    #[test]
    fn changes_on_the_bar_lines_of_other_metres() {
        let song = quarters(&[60, 64, 67, 64, 67, 71, 74, 72, 67, 64, 60])
            .metre_changes(vec![(4 * Q, Metre::new(3, 4)), (7 * Q, Metre::new(4, 4))]);
        assert_eq!(
            found(&song, 0, Mode::Major),
            [(0, 0, MAJOR), (4, 7, MAJOR), (7, 0, MAJOR)]
        );
    }

    #[test]
    fn closes_a_mixolydian_tune_from_the_seventh() {
        let song = quarters(&[67, 71, 74, 71, 72, 76, 79, 76, 65, 69, 72, 65, 67]);
        assert_eq!(
            found(&song, 7, Mode::Mixolydian),
            [(0, 7, MAJOR), (4, 0, MAJOR), (8, 5, MAJOR), (12, 7, MAJOR)]
        );
    }

    #[test]
    fn leaves_an_upbeat_without_a_chord() {
        let song = quarters(&[67, 60, 64, 67, 64, 60]).downbeat(Q);
        assert_eq!(found(&song, 0, Mode::Major), [(1, 0, MAJOR)]);
    }

    #[test]
    fn passes_over_notes_of_no_length() {
        let plain = [
            (60, Q),
            (64, Q),
            (67, Q),
            (64, Q),
            (67, Q),
            (71, Q),
            (74, Q),
            (71, Q),
            (60, 4 * Q),
        ];
        let mut graced = plain.to_vec();
        graced.insert(6, (73, 0));
        let key = Key::new(0, Mode::Major);
        assert_eq!(chords(&tune(&graced), key), chords(&tune(&plain), key));
        assert_eq!(chords(&tune(&plain), key).unwrap().len(), 3);
    }

    #[test]
    fn moves_with_the_key() {
        let keys = [60, 64, 67, 64, 62, 65, 69, 65, 67, 71, 74, 71, 60];
        let low = chords(&quarters(&keys), Key::new(0, Mode::Major)).unwrap();
        let high = chords(&quarters(&keys.map(|k| k + 5)), Key::new(5, Mode::Major)).unwrap();
        let raised = low
            .iter()
            .map(|(tick, c)| (*tick, Chord::new((c.root + 5) % 12, c.kind)));
        assert_eq!(raised.collect::<Vec<_>>(), high);
        assert_eq!(
            chords(&quarters(&keys), Key::new(240, Mode::Major)).unwrap(),
            low,
            "a tonic octaves up"
        );
    }

    #[test]
    fn holds_few_chords_under_chant() {
        let keys = [65, 65, 67, 65, 64, 62, 60, 64, 65, 64];
        let mut notes: Vec<(u8, i64)> = keys.iter().map(|&key| (key, Q / 2)).collect();
        notes.push((62, Q));
        let song = tune(&notes).chant(Chant::default());
        let roots: Vec<_> = found(&song, 2, Mode::Dorian)
            .iter()
            .map(|c| (c.1, c.2))
            .collect();
        assert_eq!(roots, [(2, MINOR), (0, MAJOR), (2, MINOR)]);
        let one_neume = tune(&notes).chant(Chant::default().neumes(vec![0]));
        assert_eq!(found(&one_neume, 2, Mode::Dorian).len(), 1);
    }

    #[test]
    fn leaves_the_raised_seventh_out_of_chant() {
        let mut song = quarters(&[62, 65, 69, 70, 69, 64, 64, 69, 64, 64, 69, 65, 64, 60, 62]);
        for i in [4, 10] {
            song.notes[i] = song.notes[i].phrase_end();
        }
        let dominant = |found: &[(i64, u8, ChordKind)]| found.iter().any(|c| c.1 == 9);
        assert!(dominant(&found(&song, 2, Mode::Minor)));
        let song = song.chant(Chant::default());
        assert!(!dominant(&found(&song, 2, Mode::Minor)));
    }

    #[test]
    fn refuses_what_is_no_tune() {
        let key = Key::new(0, Mode::Major);
        let song = quarters(&[60, 64, 67, 60]);
        assert!(!chords(&song, key).unwrap().is_empty());
        assert_eq!(chords(&quarters(&[]), key), Ok(Vec::new()));
        let refused = |tune: Tune, error| assert_eq!(chords(&tune, key), Err(error), "{tune:?}");
        for quarter in [0, -4, 2, 6, 1 << 21, i64::MIN] {
            let tune = Tune {
                quarter,
                ..song.clone()
            };
            refused(tune, TuneError::Quarter { quarter });
        }
        for end in [3 * Q, i64::MAX] {
            refused(song.clone().end(end), TuneError::End { end });
        }
        for (start, length) in [
            (0, Q),
            (-1, 1),
            (4 * Q, -1),
            (i64::MAX, 1),
            (4 * Q, i64::MAX),
        ] {
            let mut song = song.clone();
            song.notes.push(TuneNote::new(60, start, length));
            refused(song, TuneError::Note { at: 4 });
        }
        let downbeat = i64::MIN;
        let changes = vec![(2 * Q, Metre::new(3, 4)), (Q, Metre::new(2, 4))];
        for (tune, error) in [
            (
                song.clone().downbeat(downbeat),
                TuneError::Downbeat { downbeat },
            ),
            (
                song.clone().metre_changes(changes),
                TuneError::MetreChange { at: 1 },
            ),
            (
                song.clone().caesuras(vec![(1, i64::MAX)]),
                TuneError::Caesura { at: 0 },
            ),
        ] {
            // Chant reads nothing of the bars.
            assert!(chords(&tune.clone().chant(Chant::default()), key).is_ok());
            refused(tune, error);
        }
    }

    #[test]
    fn takes_bars_of_any_length() {
        let keys = [60, 64, 67, 64, 67, 71, 74, 71, 60];
        let song = quarters(&keys).metre(Metre::new(300, 4));
        assert_eq!(found(&song, 0, Mode::Major), [(0, 0, MAJOR)]);
        for metre in [Metre::new(u32::MAX, 1), Metre::new(1, u32::MAX)] {
            assert!(!found(&song.clone().metre(metre), 0, Mode::Major).is_empty());
            let changed = song.clone().metre_changes(vec![(4 * Q, metre)]);
            assert!(!found(&changed, 0, Mode::Major).is_empty());
        }
    }
}
