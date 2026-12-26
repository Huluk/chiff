//! Notes made up under a melody for the hand that plays it, so that it sounds
//! fuller.
//!
//! How many a note gets, and which, is fitted to the songs of the OpenScore
//! Lieder Corpus (see `CREDITS.md`), where the right hand of the piano plays
//! the singer's melody: 20 783 notes in 675 songs. A third of them stand
//! alone, four in ten have one note under them and the others two or more.

use crate::improvise::melody::lead_line;
use crate::{Event, Hand, InstrumentKind, Lead, Pitch, Style, Track, TrackNote};

use crate::arrange::bars::Bars;
use crate::arrange::bass::in_chord;
use crate::arrange::hands::{HandError, harmonized, upper_strikes};
use crate::arrange::harmony::{Harmony, Key, Quality};
use crate::plan::rules::key_of;

/// The most notes added under one of the melody.
const MOST: usize = 2;

/// How likely, as a logarithm, one and two notes are under a note against
/// none: of all; on a bar, on another beat and off them; for lengths up to 0.4,
/// 0.7 and 1.3 beats and longer ones; where the melody repeats its note.
const OF_ALL: [f64; MOST] = [0.53, 0.09];
const PLACED: [[f64; 3]; MOST] = [[0.65, 0.17, -0.52], [0.69, 0.27, -0.76]];
const LASTING: [[f64; 4]; MOST] = [[-0.11, 0.1, 0.07, 0.26], [-0.43, -0.12, 0.14, 0.61]];
const REPEATED: [f64; MOST] = [0.46, 0.73];

/// How likely each count is after each: a texture stays for a while.
const AFTER: [[f64; MOST + 1]; MOST + 1] = [
    [1.35, -0.4, -0.96],
    [-0.15, 0.97, -0.82],
    [-0.45, -0.52, 0.97],
];

/// How much the place of a note and the count before it weigh. Fitted, both are
/// 1; the likeliest counts of all then hardly ever change, so they are set for
/// the shares and the changes of the songs: 1 in 3.
const BY_PLACE: f64 = 2.0;
const BY_TEXTURE: f64 = 0.25;

/// For each note under a melody below D4, which has little room, and from D5
/// on.
const LOW_MELODY: (u8, f64) = (62, -1.26);
const HIGH_MELODY: (u8, f64) = (74, 0.2);

/// How likely the lowest and, of two, the upper note lies 2 to 12 semitones
/// under the melody.
const ONE: [f64; 11] = [-1.1, 1.4, 1.1, 0.1, 0.8, 0.2, 0.3, 0.4, -1.2, -2.2, 0.3];
const LOWER: [f64; 11] = [0.0, -0.4, -1.5, 0.4, 0.8, 0.3, 0.9, 1.1, -0.4, -0.7, -0.5];
const UPPER: [f64; 11] = [-0.8, 0.3, 0.4, 0.1, 0.7, 0.6, 0.0, -0.2, -0.2, -0.9, 0.0];

/// What one note, and each of two, pays or gains.
struct Voicing {
    out_of_chord: f64,
    out_of_key: f64,
    /// For each semitone moved, for staying on its key, for keeping its
    /// distance from the melody to a semitone, and for a fifth from it again.
    moved: f64,
    stays: f64,
    parallel: f64,
    fifths: f64,
}

const VOICING: [Voicing; MOST] = [
    Voicing {
        out_of_chord: -2.2,
        out_of_key: -1.8,
        moved: -0.5,
        stays: -0.7,
        parallel: 1.5,
        fifths: -1.6,
    },
    Voicing {
        out_of_chord: -2.7,
        out_of_key: -1.2,
        moved: -0.4,
        stays: 0.4,
        parallel: 0.7,
        fifths: -1.5,
    },
];

/// Two notes a tone or less apart.
const CLOSE: f64 = -1.2;

/// The lowest key added: below it 1 in 30 lies in the songs.
const LOWEST: u8 = 55;

/// A note of the melody, and what is known of its place.
struct Sung<'a> {
    note: &'a TrackNote,
    key: u8,
    chord: (u8, Quality),
    /// Indices into [`PLACED`] and [`LASTING`].
    placed: usize,
    lasting: usize,
    /// Whether it follows the one before without a rest.
    follows: bool,
}

/// `track` with notes made up under its melody, in the hand that plays it,
/// for a piano: to call before [`crate::arrange::left_hand()`], which stays below them.
///
/// The key and the chords are those of `harmony`, best the same for both hands;
/// [`harmonize()`](crate::arrange::harmonize()) finds the chords where they are not
/// known. Before the first of them nothing is added.
///
/// `amount` is how many, from 0, none, to 1, two under nearly every note; more
/// than 1 counts as 1, less than 0 and NaN as 0. At a half there are about as
/// many as in the songs of 19th-century composers: more on beats and long
/// notes, fewer on quick ones, and the same number for a while.
///
/// The notes last as long as the melody's and lie at most an octave under it.
/// They are added after the events of the track; a [`Style::Melody`] becomes a
/// [`Style::Harmony`] led by its highest notes. The same track and bars give
/// the same notes.
///
/// It is refused on another instrument, in another style or without a lead,
/// where a note is already of the lower hand, where the planner refuses its
/// times, and for the bars as in [`crate::arrange::left_hand()`].
pub fn right_hand(
    mut track: Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    let added = made_up(&track, bars, amount, harmony)?;
    if added.is_empty() {
        return Ok(track);
    }
    if track.style == Style::Melody {
        track.style = Style::Harmony(Lead::Highest);
    }
    track.events.extend(added.into_iter().map(Event::Note));
    Ok(track)
}

fn made_up(
    track: &Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Result<Vec<TrackNote>, HandError> {
    if track.instrument.kind() != InstrumentKind::Piano {
        return Err(HandError::Instrument);
    }
    if !bars.are_valid() {
        return Err(HandError::Bars);
    }
    let struck = upper_strikes(track)?;
    let led = lead_line(track).ok_or(HandError::Style)?;
    if amount.is_nan() || amount <= 0.0 {
        return Ok(Vec::new());
    }
    let (spans, chords) = harmonized(&struck, bars, &harmony.chords);
    let mut melody: Vec<&TrackNote> = Vec::new();
    for event in &track.events {
        if let Event::Note(note) = event
            && note.hand == Hand::Upper
            && led.contains(&(note.start, key_of(note.pitch)))
        {
            melody.push(note);
        }
    }
    melody.sort_by_key(|note| note.start);
    melody.dedup_by_key(|note| note.start);
    let mut sung: Vec<Sung> = Vec::new();
    let mut until = None;
    for note in melody {
        let end = note.start.0.saturating_add(note.length.0);
        let before = until.replace(end);
        // A note with others in its hand is as it is meant.
        let alone = struck
            .iter()
            .filter(|other| other.start == note.start)
            .count()
            == 1;
        let span = spans
            .iter()
            .position(|span| (span.start..span.end).contains(&note.start));
        let (Some(span), true) = (span, alone) else {
            until = None;
            continue;
        };
        let beat = (spans[span].end.0 - spans[span].start.0) as f64 / f64::from(spans[span].beats);
        let at = (note.start.0 - spans[span].start.0) as f64 / beat;
        let on_beat = (at - at.round()).abs() < 0.06;
        let lasts = note.length.0 as f64 / beat;
        sung.push(Sung {
            note,
            key: key_of(note.pitch),
            chord: chords[span],
            placed: match on_beat {
                true if spans[span].first && at.round() == 0.0 => 0,
                true => 1,
                false => 2,
            },
            lasting: [0.4, 0.7, 1.3]
                .iter()
                .filter(|&&most| lasts >= most)
                .count(),
            follows: before.is_some_and(|end| (note.start.0 - end) as f64 <= 0.25 * beat),
        });
    }
    let counts = counts(&sung, amount.min(1.0));
    let mut added = Vec::new();
    for (note, keys) in sung.iter().zip(voiced(&sung, &counts, harmony.key)) {
        added.extend(keys.into_iter().map(|key| {
            let mut under = note.note.clone();
            under.pitch = Pitch::Key(key);
            under
        }));
    }
    Ok(added)
}

/// The sets of `count` keys that may go under `sung`.
fn sets(sung: &Sung, count: usize) -> Vec<Vec<u8>> {
    let far = (2..=12).filter(|far| sung.key >= LOWEST + far);
    match count {
        1 => far.map(|far| vec![sung.key - far]).collect(),
        2 => far
            .clone()
            .flat_map(|low| {
                let upper = far.clone().filter(move |&up| up < low);
                upper.map(move |up| vec![sung.key - low, sung.key - up])
            })
            .collect(),
        _ => vec![Vec::new()],
    }
}

/// The likeliest number of notes under each of `sung`, as a whole.
fn counts(sung: &[Sung], amount: f64) -> Vec<usize> {
    let amount = amount.min(0.98);
    let more = (amount / (1.0 - amount)).ln();
    likeliest(
        sung.len(),
        |i| {
            let note = &sung[i];
            let fits = |count: usize| {
                let Some(at) = count.checked_sub(1) else {
                    return 0.0;
                };
                let mut by_place = PLACED[at][note.placed] + LASTING[at][note.lasting];
                if note.follows && i > 0 && sung[i - 1].key == note.key {
                    by_place += REPEATED[at];
                }
                let mut each = 0.0;
                if note.key < LOW_MELODY.0 {
                    each += LOW_MELODY.1;
                }
                if note.key >= HIGH_MELODY.0 {
                    each += HIGH_MELODY.1;
                }
                OF_ALL[at] + BY_PLACE * (by_place + count as f64 * each) + count as f64 * more
            };
            let some = (0..=MOST).filter(|&count| !sets(note, count).is_empty());
            some.map(|count| (count, fits(count))).collect()
        },
        |i, from, to| {
            if sung[i].follows {
                BY_TEXTURE * AFTER[*from][*to]
            } else {
                0.0
            }
        },
    )
}

/// The likeliest keys under each of `sung`, `counts` of them, as a whole.
fn voiced(sung: &[Sung], counts: &[usize], tonality: Key) -> Vec<Vec<u8>> {
    likeliest(
        sung.len(),
        |i| {
            let note = &sung[i];
            let sets = sets(note, counts[i]).into_iter();
            sets.map(|keys| {
                let likely = by_themselves(note, &keys, tonality);
                (keys, likely)
            })
            .collect()
        },
        |i, from, to| {
            if !sung[i].follows || from.len() != to.len() || to.is_empty() {
                return 0.0;
            }
            let voicing = &VOICING[to.len() - 1];
            let (before, now) = (sung[i - 1].key, sung[i].key);
            let each = from.iter().zip(to).map(|(&from, &to)| {
                let (was, is) = (before - from, now - to);
                let mut likely = voicing.moved * f64::from(from.abs_diff(to));
                if from == to {
                    likely += voicing.stays;
                }
                if was.abs_diff(is) <= 1 {
                    likely += voicing.parallel;
                }
                if was == 7 && is == 7 && before != now {
                    likely += voicing.fifths;
                }
                likely
            });
            each.sum()
        },
    )
}

/// How likely `keys`, from the lowest on, are under `sung`, whatever is before.
fn by_themselves(sung: &Sung, keys: &[u8], tonality: Key) -> f64 {
    let far = |key: u8| usize::from(sung.key - key - 2);
    let mut likely = match keys {
        [one] => ONE[far(*one)],
        [low, up] => {
            let close = if up - low < 3 { CLOSE } else { 0.0 };
            LOWER[far(*low)] + UPPER[far(*up)] + close
        }
        _ => return 0.0,
    };
    let voicing = &VOICING[keys.len() - 1];
    for &key in keys {
        if in_chord(key, sung.chord) == Some(3) {
            likely += voicing.out_of_chord;
        }
        if !tonality.allows(key % 12) {
            likely += voicing.out_of_key;
        }
    }
    likely
}

/// The likeliest choice for each of `count` places, as a whole (Viterbi):
/// `options` gives those of a place and how likely each is by itself, `step`
/// how likely one is after one of the place before.
fn likeliest<T: Clone>(
    count: usize,
    options: impl Fn(usize) -> Vec<(T, f64)>,
    step: impl Fn(usize, &T, &T) -> f64,
) -> Vec<T> {
    let mut places: Vec<Vec<(T, f64, usize)>> = Vec::with_capacity(count);
    for i in 0..count {
        let place = options(i).into_iter().map(|(option, likely)| {
            let mut best = (f64::NEG_INFINITY, 0);
            for (from, (before, score, _)) in places.last().into_iter().flatten().enumerate() {
                let score = score + step(i, before, &option);
                if score > best.0 {
                    best = (score, from);
                }
            }
            let before = if i == 0 { 0.0 } else { best.0 };
            (option, before + likely, best.1)
        });
        let place = place.collect();
        places.push(place);
    }
    let mut chosen = Vec::with_capacity(count);
    let mut at = places.last().map_or(0, |last| {
        let best = (0..last.len()).max_by(|&a, &b| last[a].1.total_cmp(&last[b].1));
        best.unwrap_or(0)
    });
    for place in places.iter().rev() {
        let (option, _, from) = &place[at];
        chosen.push(option.clone());
        at = *from;
    }
    chosen.reverse();
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::{Chord, ChordKind, Figure, Mode, harmonize, left_hand};
    use crate::improvise::expression;
    use crate::{Harp, Instrument, Micros, Part, Piano, Session};

    fn greensleeves() -> (Track, Bars) {
        let tune = [
            (69, 1),
            (72, 2),
            (74, 1),
            (76, 2),
            (77, 1),
            (76, 1),
            (74, 2),
            (71, 1),
            (67, 2),
            (69, 1),
            (71, 1),
            (72, 2),
            (69, 1),
            (69, 2),
            (68, 1),
            (69, 1),
            (71, 2),
            (68, 1),
            (64, 3),
        ];
        let (mut at, mut events) = (0, Vec::new());
        for (key, eighths) in tune {
            let (start, length) = (Micros(at * 300_000), Micros(eighths * 300_000));
            events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
            at += eighths;
        }
        let piano = Instrument::Piano(Piano::default());
        let starts = (0..=5).map(|i| Micros(300_000 + i * 1_800_000)).collect();
        let bars = Bars::new(starts, 2).division(3);
        (Track::new(piano, Style::Melody, events), bars)
    }

    fn in_a_minor(track: &Track, bars: &Bars) -> Harmony {
        harmonize(track, bars, Key::new(9, Mode::Minor)).unwrap()
    }

    fn notes(track: &Track) -> Vec<TrackNote> {
        let notes = track.events.iter().filter_map(|event| match event {
            Event::Note(note) => Some(note.clone()),
            _ => None,
        });
        notes.collect()
    }

    /// More with a greater amount, each with a note of the melody and at most
    /// an octave under it, and the melody and the lower hand keep their place.
    #[test]
    fn plays_under_the_melody() {
        let (track, bars) = greensleeves();
        let count = track.events.len();
        let harmony = in_a_minor(&track, &bars);
        let fuller = |amount| right_hand(track.clone(), &bars, amount, &harmony).unwrap();
        assert_eq!(fuller(0.0), track);
        assert_eq!(fuller(f64::NAN), track);
        let mut before = 0;
        for amount in [0.2, 0.5, 0.9] {
            let fuller = fuller(amount);
            // The melody is the same, and so are its chords.
            assert_eq!(in_a_minor(&fuller, &bars), harmony);
            assert_eq!(fuller.events[..count], track.events);
            let led = lead_line(&fuller);
            assert_eq!(led, lead_line(&track));
            let all = notes(&fuller);
            let (melody, added) = all.split_at(count);
            assert!(added.len() > before, "{amount}: {}", added.len());
            before = added.len();
            for note in added {
                let over = melody.iter().find(|over| over.start == note.start).unwrap();
                assert_eq!(over.length, note.length);
                let far = key_of(over.pitch) - key_of(note.pitch);
                assert!((2..=12).contains(&far));
            }
            let both = left_hand(fuller, &bars, Figure::Broken, &harmony);
            let both = notes(&both.unwrap());
            let (upper, lower) = both.split_at(count + added.len());
            for low in lower {
                assert_eq!(low.hand, Hand::Lower);
                let end = |n: &TrackNote| n.start.0 + n.length.0;
                let crossed = upper.iter().any(|up| {
                    up.start == low.start
                        && end(up) > low.start.0
                        && key_of(up.pitch) <= key_of(low.pitch)
                });
                assert!(!crossed);
            }
        }
        // The melody still stands out.
        let shaped = notes(&expression(fuller(0.5), 0.5));
        let (melody, added) = shaped.split_at(count);
        for note in added {
            let over = melody.iter().find(|over| over.start == note.start).unwrap();
            // The planner has them 9 dB softer still.
            assert!(note.gain_db < over.gain_db + 2.0);
        }
    }

    /// The notes are of the chords given, and none come before the first.
    #[test]
    fn keeps_to_the_chords_given() {
        let (track, bars) = greensleeves();
        let count = track.events.len();
        let from = bars.starts[1];
        let chord = Chord::new(9, ChordKind::Minor);
        let given = Harmony::new(Key::new(9, Mode::Dorian), vec![(from, chord)]);
        let fuller = right_hand(track, &bars, 0.9, &given).unwrap();
        let added = notes(&fuller).split_off(count);
        assert!(!added.is_empty());
        assert!(added.iter().all(|note| note.start >= from));
        let of_chord = |note: &&TrackNote| [0, 4, 9].contains(&(key_of(note.pitch) % 12));
        assert!(added.iter().filter(of_chord).count() * 3 > added.len() * 2);
    }

    #[test]
    fn refuses_other_tracks_and_plans_its_own() {
        let (track, bars) = greensleeves();
        let harmony = in_a_minor(&track, &bars);
        let fuller = right_hand(track.clone(), &bars, 0.5, &harmony).unwrap();
        let session = Session::new(48_000).unwrap();
        assert!(Part::track(&session, &fuller).is_ok());
        let both = left_hand(track.clone(), &bars, Figure::Broken, &harmony).unwrap();
        let mut harp = track.clone();
        harp.instrument = Instrument::Harp(Harp::default());
        let mut blocks = track.clone();
        blocks.style = Style::Harmony(Lead::None);
        let mut early = track.clone();
        if let Event::Note(note) = &mut early.events[0] {
            note.start = Micros(-1);
        }
        let lower = HandError::LowerHand {
            at: track.events.len(),
        };
        for (left, error) in [
            (both, lower),
            (harp, HandError::Instrument),
            (blocks, HandError::Style),
            (early, HandError::Event { at: 0 }),
        ] {
            assert_eq!(right_hand(left, &bars, 0.5, &harmony), Err(error));
        }
        let none = Bars::new(Vec::new(), 2);
        let refused = right_hand(track, &none, 0.5, &harmony);
        assert_eq!(refused, Err(HandError::Bars));
    }
}
