//! What an organist adds to a tune: in a hymn, runs from line to line under a
//! plain tune; in a solo, runs, trills and mordents on most of its notes.
//!
//! The hymn follows what J. Adlung (1758), J. S. Petri (1782) and J. H. Knecht
//! (1795) ask of those who play for a congregation; the solo has the ornaments
//! of chorale preludes by Buxtehude and Bach as often as those have them
//! (`solo_tables.rs`). `doc/dev/arranging.md` has both.

use crate::arrange::bars::Bars;
use crate::arrange::form::{closes_by_step, endings};
use crate::arrange::harmony::{Harmony, Mode};
use crate::arrange::ornaments::{BAR, BEAT, Line, Ornamented, Place, places};
use crate::arrange::solo_tables::{LEANED, MORDENTS, PLAIN, RUNS};
use crate::plan::ornaments::fits_ornament;
use crate::plan::rules::{key_of, sound_seed};
use crate::random::Random;
use crate::{Ornament, Track, TrackNote};

/// How much a note must sound like the last of a line to be one.
const ENDS: f64 = 0.4;

/// The shortest note of a run between the lines of a hymn: a pipe speaks in full within
/// 110 ms.
const QUICK: f64 = 125_000.0;

/// The shortest of a run in a solo. The commonest note of the preludes counted lasts
/// 225 to 485 ms at the tempo organists take (`doc/dev/arranging.md`).
const SUNG_OUT: f64 = 200_000.0;

/// A beat from which a hymn is slow.
const SLOW: f64 = 750_000.0;

/// How many beats the last note of a line lasts at least, up to the next line, for
/// a run in it, and for a long one.
const LINGERS: f64 = 1.5;
const RESTS: f64 = 2.9;

/// How many times `amount` is the share of the lines that a run leads on from.
const LINES: f64 = 1.5;

/// How often each kind of run comes in a hymn: one or two leading notes, a short run
/// and a long one. By judgement.
const LEADING: f64 = 1.0;
const SHORT: f64 = 1.5;
const LONG: f64 = 1.2;

/// The shortest beat of a plain tune that a solo divides, into four; quicker ones are
/// taken two by two.
const DIVIDED: f64 = 4.0 * SUNG_OUT;

/// How many times `amount` is the share of the closing notes with a trill in a solo.
const CLOSING: f64 = 1.8;

/// How much rarer a run is right after one of the same kind.
const AGAIN: f64 = 0.3;

/// The melody and what is heard of its form.
struct Tune<'a, 'n> {
    track: &'a Track,
    notes: &'a [(usize, &'n TrackNote)],
    places: Vec<Option<Place>>,
    ends: Vec<f64>,
}

impl<'a, 'n> Tune<'a, 'n> {
    fn new(melody: &'a Line<'n>, track: &'a Track, bars: &Bars, harmony: &Harmony) -> Self {
        let (places, weights) = places(melody, bars);
        Tune {
            track,
            notes: melody,
            places,
            ends: endings(melody, &weights, harmony),
        }
    }

    /// How many beats pass from the note `i` to the next, and how long one lasts, in
    /// µs; none for the last note and outside the bars.
    fn beats(&self, i: usize) -> Option<(f64, f64)> {
        let beat = self.places[i].as_ref()?.beat_lasts;
        let next = self.notes.get(i + 1)?.1.start.0;
        Some(((next - self.notes[i].1.start.0) as f64 / beat, beat))
    }

    fn random(&self, i: usize) -> Random {
        let note = self.notes[i].1;
        Random::new(sound_seed(self.track.seed, note.start, &[note.pitch]) as i64)
    }
}

/// `notes` as long as a beat divided by `division`, at the end of a note of so many
/// `beats`; none where they are under `quick` or do not come out even.
fn run(notes: u8, division: f64, (beats, beat): (f64, f64), quick: f64) -> Option<Ornament> {
    let parts = beats * division;
    let even = (parts - parts.round()).abs() < 0.1 && parts < 256.0;
    let parts = parts.round() as u8;
    (even && beat / division >= quick && notes < parts).then_some(Ornament::Run { notes, parts })
}

/// One of `options` by how likely each is, 0 to 1 deciding.
fn drawn<T: Copy>(options: &[(T, f64)], draw: f64) -> Option<T> {
    let all: f64 = options.iter().map(|option| option.1).sum();
    let mut left = draw * all;
    let found = options.iter().find(|(_, share)| {
        left -= share;
        left < 0.0
    });
    found.or(options.last()).map(|option| option.0)
}

/// Runs on the last notes of the lines of a hymn, each into the next line.
pub(super) fn hymn<'n>(
    melody: &Line<'n>,
    track: &Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Vec<(usize, Ornamented<'n>)> {
    let tune = Tune::new(melody, track, bars, harmony);
    let mut chosen = Vec::new();
    for (i, &(at, note)) in melody.iter().enumerate() {
        let Some(beats) = tune.beats(i) else {
            continue;
        };
        let mut random = tune.random(i);
        let (some, which) = (random.next_double(), random.next_double());
        if tune.ends[i] < ENDS || beats.0 < LINGERS || some >= LINES * amount {
            continue;
        }
        let division = f64::from(bars.division);
        let sad = harmony.key.mode == Mode::Minor && beats.1 >= SLOW;
        let long = if beats.0 >= RESTS && !sad { LONG } else { 0.0 };
        let kinds = [
            (run(1, division, beats, QUICK), 0.5 * LEADING),
            (run(2, division, beats, QUICK), 0.5 * LEADING),
            (run(3, 2.0 * division, beats, QUICK), SHORT),
            (run(7, 2.0 * division, beats, QUICK), long),
        ];
        let fits = |ornament: &Ornament| fits_ornament(track, at, *ornament);
        let kinds = kinds.into_iter().filter(|kind| kind.1 > 0.0);
        let kinds = kinds.filter_map(|(run, often)| Some((run.filter(fits)?, often)));
        let kinds: Vec<(Ornament, f64)> = kinds.collect();
        let ornament = drawn(&kinds, which);
        chosen.extend(ornament.map(|ornament| (at, Ornamented { note, ornament })));
    }
    chosen
}

/// Ornaments on most notes of a tune that is played alone, over softer voices.
pub(super) fn solo<'n>(
    melody: &Line<'n>,
    track: &Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Vec<(usize, Ornamented<'n>)> {
    let tune = Tune::new(melody, track, bars, harmony);
    let mut chosen: Vec<(usize, Ornamented)> = Vec::new();
    let mut last = None;
    for (i, &(at, note)) in melody.iter().enumerate() {
        let before = std::mem::take(&mut last);
        let Some((beats, beat)) = tune.beats(i) else {
            continue;
        };
        let on_beat = tune.places[i]
            .as_ref()
            .is_some_and(|place| matches!(place.beat, BAR | BEAT));
        let mut random = tune.random(i);
        let (some, which) = (random.next_double(), random.next_double());
        let fits = |ornament: &Ornament| fits_ornament(track, at, *ornament);
        let closing = |i| closes_by_step(melody, &tune.ends, i);
        let closes = closing(i) * (1.0 - closing(i + 1)) >= ENDS;
        let trill = Ornament::ClosedTrill;
        let ornament = if closes && fits(&trill) {
            (some < CLOSING * amount).then_some(trill)
        } else if on_beat && beats > 0.9 && some < (1.0 - PLAIN) * amount {
            // A beat of the tune, as slow as those the runs were counted in.
            let mut beat = (beats, beat);
            while beat.1 < DIVIDED {
                beat = (beat.0 / 2.0, beat.1 * 2.0);
            }
            // What closes no line but stands where it is lingered on.
            let ends = tune.ends[i] >= ENDS;
            let runs = RUNS.iter().filter(|run| !ends || run.0 <= 3);
            let runs = runs.map(|&(notes, parts, often)| {
                // Half as many, each as long again, where they would be too quick.
                let halved = parts == 8 && beat.1 / 8.0 < SUNG_OUT;
                let (notes, parts) = if halved {
                    (notes.div_ceil(2).min(3), 4)
                } else {
                    (notes, parts)
                };
                // Three to a beat, or six, where the bars are so.
                let parts = if bars.division == 3 {
                    parts / 4 * 3
                } else {
                    parts
                };
                let most = (beat.0 * f64::from(parts)).round() as u8;
                let notes = notes.min(most.saturating_sub(1));
                (run(notes, f64::from(parts), beat, SUNG_OUT), often)
            });
            let up = i.checked_sub(1).map_or(0, |i| {
                i16::from(key_of(note.pitch)) - i16::from(key_of(melody[i].1.pitch))
            });
            let lean = if up < 0 {
                Ornament::LeanAbove
            } else {
                Ornament::LeanBelow
            };
            let near = (1..=4).contains(&up.abs());
            let signs = [
                (Some(Ornament::Mordent), MORDENTS),
                (Some(lean), if near && !ends { LEANED } else { 0.0 }),
            ];
            let all = runs.chain(signs).filter(|kind| kind.1 > 0.0);
            let all = all.map(|(kind, often)| {
                let again = before.is_some() && before == kind;
                (kind, if again { AGAIN * often } else { often })
            });
            let all: Vec<(Option<Ornament>, f64)> = all.collect();
            // One that cannot be played gives a plain note, no other kind more often.
            drawn(&all, which).flatten().filter(fits)
        } else {
            None
        };
        last = ornament;
        chosen.extend(ornament.map(|ornament| (at, Ornamented { note, ornament })));
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, in_key, melody, on};
    use crate::arrange::{Key, OrnamentStyle, ornaments};
    use crate::{Instrument, Organ};

    /// A hymn of four lines in G, each closing with a long note.
    const LINES_OF: [(u8, i64); 24] = [
        (67, 1),
        (69, 1),
        (71, 1),
        (72, 1),
        (71, 1),
        (69, 3),
        (71, 1),
        (72, 1),
        (74, 1),
        (72, 1),
        (69, 1),
        (71, 3),
        (74, 1),
        (72, 1),
        (71, 1),
        (69, 1),
        (71, 1),
        (74, 3),
        (72, 1),
        (71, 1),
        (69, 1),
        (71, 1),
        (69, 1),
        (67, 3),
    ];
    const CLOSING_NOTES: [usize; 3] = [5, 11, 17];

    fn chosen(style: OrnamentStyle, mode: Mode, seed: u64, amount: f64) -> Vec<(usize, Ornament)> {
        let track = on(Instrument::Organ(Organ::default()), melody(&LINES_OF)).seed(seed);
        // The beat of the test's melodies lasts half a second.
        let bars = bars(16, 4);
        let harmony = in_key(&track, &bars, Key::new(7, mode));
        ornaments(&track, &bars, style, amount, Some(&harmony))
    }

    fn count(style: OrnamentStyle, amount: f64) -> f64 {
        let signs = |seed| chosen(style, Mode::Major, seed, amount).len();
        (0..200).map(signs).sum::<usize>() as f64 / 200.0
    }

    #[test]
    fn is_usual_on_the_organ() {
        let organ = Instrument::Organ(Organ::default());
        assert_eq!(OrnamentStyle::usual(&organ), OrnamentStyle::Hymn);
    }

    /// The tune stays plain: only the last notes of lines get anything, and that a run.
    #[test]
    fn leads_from_line_to_line_in_a_hymn() {
        for seed in 0..100 {
            for (at, sign) in chosen(OrnamentStyle::Hymn, Mode::Major, seed, 1.0) {
                assert!(CLOSING_NOTES.contains(&at), "{at}");
                assert!(matches!(sign, Ornament::Run { .. }), "{sign:?}");
            }
        }
        assert_eq!(count(OrnamentStyle::Hymn, 0.0), 0.0);
        assert_eq!(count(OrnamentStyle::Hymn, 1.0), 3.0);
        let half = count(OrnamentStyle::Hymn, 0.5);
        assert!((2.0..2.6).contains(&half), "{half}");
    }

    /// At 1 about as many as in the preludes, two notes in three, at a half fewer.
    #[test]
    fn colours_most_notes_of_a_solo() {
        let count = |amount| count(OrnamentStyle::Coloured, amount) / LINES_OF.len() as f64;
        let counts = [0.0, 0.25, 0.5, 0.75, 1.0].map(count);
        assert_eq!(counts[0], 0.0);
        assert!(
            counts.windows(2).all(|pair| pair[0] < pair[1]),
            "{counts:?}"
        );
        assert!((counts[4] - (1.0 - PLAIN)).abs() < 0.08, "{counts:?}");
        for seed in 0..100 {
            let signs = chosen(OrnamentStyle::Coloured, Mode::Major, seed, 1.0);
            assert!(signs.iter().all(|sign| sign.0 + 1 < LINES_OF.len()));
            assert!(signs.contains(&(22, Ornament::ClosedTrill)), "{signs:?}");
        }
    }

    /// However quick the tune, the notes of a run are as long as in the preludes.
    #[test]
    fn runs_no_quicker_than_the_preludes() {
        for seed in 0..100 {
            for (at, sign) in chosen(OrnamentStyle::Coloured, Mode::Major, seed, 1.0) {
                if let Ornament::Run { parts, .. } = sign {
                    let each = LINES_OF[at].1 * 500 / i64::from(parts);
                    assert!((200..=500).contains(&each), "{at} {sign:?}");
                }
            }
        }
    }

    /// No long run in a slow hymn in minor.
    #[test]
    fn keeps_a_sad_hymn_quiet() {
        let slow = |mode| {
            let mut track = on(Instrument::Organ(Organ::default()), melody(&LINES_OF));
            for event in &mut track.events {
                if let crate::Event::Note(note) = event {
                    (note.start.0, note.length.0) = (2 * note.start.0, 2 * note.length.0);
                }
            }
            let slow = Bars::new((0..17).map(|i| crate::Micros(i * 4_000_000)).collect(), 4);
            let harmony = in_key(&track, &slow, Key::new(7, mode));
            let mut long = 0;
            for seed in 0..100 {
                let track = track.clone().seed(seed);
                let signs = ornaments(&track, &slow, OrnamentStyle::Hymn, 1.0, Some(&harmony));
                let is_long = |sign: &&(usize, Ornament)| matches!(sign.1, Ornament::Run { notes, .. } if notes > 3);
                long += signs.iter().filter(is_long).count();
            }
            long
        };
        assert_eq!(slow(Mode::Minor), 0);
        assert!(slow(Mode::Major) > 30);
    }
}
