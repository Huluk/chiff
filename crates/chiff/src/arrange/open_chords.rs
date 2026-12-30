//! Left hands of open chords, which leave a moving tune alone: a chord let ring
//! at each change, a figure that rises while the tune holds a note, and strong
//! and weak beats.
//!
//! After what harpists play and advise (`doc/dev/arranging.md`): chords spread wide, no
//! third under C3, the bass on the beat and the chord rolled after it. The
//! numbers are set by ear.

use crate::arrange::bars::Bars;
use crate::arrange::form::endings;
use crate::arrange::hands::{Span, Strike};
use crate::arrange::harmony::{Harmony, Quality};
use crate::arrange::left_hand::UNDER_MELODY;
use crate::arrange::style::Figure;
use crate::instrument::harp::roll::{self, Gaps};
use crate::plan::harmony::{CHORD_SPREAD, level_under_lead};
use crate::plan::rules::roll_seed;
use crate::signal::amplitude_db;
use crate::{Hand, Lead, Micros, Pitch, Style, Track, TrackNote};

/// The lowest root of a chord spread over a tenth, C2, and of a figure that
/// rises or a chord in close position.
const LOWEST_WIDE: u8 = 36;
const LOWEST_CLOSE: u8 = 45;

/// The lowest third, second and tritone: lower ones growl.
const LOWEST_THIRD: u8 = 48;

/// The time from one string of a chord to the next.
const SLOW_ROLL: i64 = 60_000;
const QUICK_ROLL: i64 = 35_000;

/// The time at the slowest that a seed draws for the quick one, as it cannot be
/// much quicker without being one chord to the planner.
const QUICK_ROLL_SLOWEST: i64 = 45_000;

/// How long a chord rings before it is struck again in the next bar.
const RINGS: i64 = 4_000_000;

/// The least time between the notes of a figure that rises, and its fewest notes.
const QUICKEST: i64 = 180_000;
const FEWEST: usize = 2;

/// How much a note must sound like an ending for the figure to rise under it,
/// and how many quarters it must last then, and else.
const ENDS: f64 = 0.4;
const HELD_AT_ENDS: f64 = 1.9;
const HELD: f64 = 2.9;

/// The levels against the tune, in dB: of a chord, of the figure that rises, and
/// of the bass, the chord on it and the one on a weak beat.
const CHORD_DB: f64 = -6.0;
const RISING_DB: f64 = -7.0;
const BASS_DB: f64 = -5.0;
const STRONG_DB: f64 = -7.0;
const WEAK_DB: f64 = -9.0;

/// A note of the hand: its key, from when to when it is held, and its level.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pluck {
    key: u8,
    start: i64,
    end: i64,
    db: f64,
}

/// A chord and how long it stays.
struct Stay {
    start: i64,
    end: i64,
    chord: (u8, Quality),
}

/// A note of the tune under which the figure rises: until when, and by how much
/// from note to note.
struct Long {
    start: i64,
    next: i64,
    quarters: f64,
    step: i64,
}

/// What the hand is written under.
struct Under<'a> {
    track: &'a Track,
    melody: &'a [Strike],
    spans: &'a [Span],
    chords: &'a [(u8, Quality)],
    harmony: &'a Harmony,
    /// Whether a note sounds as loud until its end.
    sustains: bool,
}

/// The notes of `figure` over `spans`, each with its chord, under `melody`.
pub(super) fn play(
    figure: Figure,
    track: &Track,
    bars: &Bars,
    melody: &[Strike],
    (spans, chords): (&[Span], &[(u8, Quality)]),
    harmony: &Harmony,
    sustains: bool,
) -> Vec<TrackNote> {
    // Rounded times can leave a sliver of a bar after the tune.
    let slivers = spans.iter().rev();
    let slivers = slivers.take_while(|span| span.end.0 - span.start.0 < CHORD_SPREAD.0);
    let kept = spans.len() - slivers.count();
    let under = Under {
        track,
        melody,
        spans: &spans[..kept],
        chords: &chords[..kept],
        harmony,
        sustains,
    };
    let plucks = match figure {
        Figure::StrongAndWeak => under.strong_and_weak(bars.division),
        _ => under.open(figure == Figure::Rising, &longs(melody, bars, harmony)),
    };
    let leads = matches!(
        track.style,
        Style::Melody | Style::Harmony(Lead::Highest | Lead::Given(_))
    );
    levelled(plucks, leads)
}

/// `plucks` as notes. Where one of a chord leads, the planner plays the others
/// struck with it softer; here each is to have its level.
fn levelled(plucks: Vec<Pluck>, leads: bool) -> Vec<TrackNote> {
    let note = |(i, pluck): (usize, &Pluck)| {
        let around = i.saturating_sub(4)..(i + 5).min(plucks.len());
        let with = plucks[around]
            .iter()
            .filter(|other| (other.start - pluck.start).abs() < CHORD_SPREAD.0);
        let highest = with.clone().map(|other| other.key).max() == Some(pluck.key);
        let planned = if leads && !highest {
            amplitude_db(level_under_lead(with.count()))
        } else {
            0.0
        };
        let length = Micros(pluck.end - pluck.start);
        let mut note = TrackNote::new(Pitch::Key(pluck.key), Micros(pluck.start), length);
        note.gain_db = pluck.db - planned;
        note.hand(Hand::Lower)
    };
    plucks.iter().enumerate().map(note).collect()
}

/// The highest of `melody` at a time, one after another.
fn top(melody: &[Strike]) -> Vec<Strike> {
    let mut sorted = melody.to_vec();
    sorted.sort_by_key(|note| (note.start, core::cmp::Reverse(note.key)));
    let mut line: Vec<Strike> = Vec::with_capacity(sorted.len());
    for note in sorted {
        let sounds =
            |last: &Strike| note.start.0 - last.start.0 < CHORD_SPREAD.0 || note.key < last.key;
        // Under a note held on it is no tune.
        if line
            .last()
            .is_none_or(|last| note.start >= last.end || !sounds(last))
        {
            line.push(note);
        }
    }
    line
}

/// Where the tune holds a note long enough for the figure to rise under it.
fn longs(melody: &[Strike], bars: &Bars, harmony: &Harmony) -> Vec<Long> {
    let line = top(melody);
    let notes: Vec<TrackNote> = line
        .iter()
        .map(|note| {
            let length = Micros(note.end.0 - note.start.0);
            TrackNote::new(Pitch::Key(note.key), note.start, length)
        })
        .collect();
    let bar_of = |start: i64| {
        let after = bars.starts.partition_point(|bar| bar.0 <= start);
        after.clamp(1, bars.starts.len() - 1)
    };
    let place = |note: &TrackNote| {
        let bar = bar_of(note.start.0);
        let (from, to) = (bars.starts[bar - 1].0, bars.starts[bar].0);
        ((note.start.0 - from) as f64 / (to - from) as f64, to - from)
    };
    let strong = |note: &TrackNote| {
        let (at, _) = place(note);
        let on = |place: f64| (at - place).abs() < 0.02;
        if on(0.0) || bars.halved() && on(0.5) {
            1.0
        } else {
            0.3
        }
    };
    let weights: Vec<f64> = notes.iter().map(strong).collect();
    let notes: Vec<(usize, &TrackNote)> = notes.iter().enumerate().collect();
    let ends = endings(&notes, &weights, harmony);
    let nexts = line.iter().skip(1).map(|note| note.start.0);
    let last = line.last().map(|note| note.end.0);
    let found = notes.iter().zip(nexts.chain(last)).zip(ends);
    let found = found.filter_map(|((&(_, note), next), ends)| {
        let beat = place(note).1 / i64::from(bars.beats);
        // A beat of three parts is a dotted quarter.
        let (quarter, part) = match bars.division {
            3 => (beat * 2 / 3, beat / 3),
            _ => (beat, beat / 2),
        };
        let quarters = (next - note.start.0) as f64 / quarter.max(1) as f64;
        let least = if ends >= ENDS { HELD_AT_ENDS } else { HELD };
        let step = if part >= QUICKEST { part } else { beat };
        (quarters >= least && step > 0).then_some(Long {
            start: note.start.0,
            next,
            quarters,
            step,
        })
    });
    found.collect()
}

/// The root of a chord, at `lowest` or above.
fn root(chord: (u8, Quality), lowest: u8) -> u8 {
    lowest + (chord.0 + 12 - lowest % 12) % 12
}

/// Whether the note `above` a low bass is too close to it to sound clear.
fn growls(bass: u8, above: u8) -> bool {
    (1..=6).contains(&above) && bass + above < LOWEST_THIRD
}

impl Under<'_> {
    /// The lowest key of the tune that sounds from `from` to `to`.
    fn lowest(&self, from: i64, to: i64) -> Option<u8> {
        let sounds = |note: &&Strike| note.start.0 < to && note.end.0 > from;
        self.melody.iter().filter(sounds).map(|n| n.key).min()
    }

    /// The highest key the hand may play from `from` to `to`.
    fn ceiling(&self, from: i64, to: i64) -> u8 {
        self.lowest(from, to)
            .map_or(127, |key| key.saturating_sub(UNDER_MELODY))
    }

    /// Each chord for as long as it stays, but from a bar on again where it has
    /// rung for long.
    fn stays(&self) -> Vec<Stay> {
        let mut stays: Vec<Stay> = Vec::new();
        for (span, &chord) in self.spans.iter().zip(self.chords) {
            let (start, end) = (span.start.0, span.end.0);
            match stays.last_mut() {
                Some(stay)
                    if stay.chord == chord
                        && stay.end == start
                        && !(span.first && end - stay.start > RINGS) =>
                {
                    stay.end = end;
                }
                _ => stays.push(Stay { start, end, chord }),
            }
        }
        stays
    }

    /// Strikes `keys` one after another from the first at `start` on, `apart`
    /// each, less where the chord is short, all until `end`.
    fn roll(&self, keys: &[u8], start: i64, end: i64, apart: i64, db: f64) -> Vec<Pluck> {
        let apart = if self.sustains {
            0
        } else {
            apart.min((end - start) / 8)
        };
        let pitches: Vec<Pitch> = keys.iter().map(|&key| Pitch::Key(key)).collect();
        let seed = roll_seed(self.track, Micros(start), &pitches);
        // Each a note alone to the planner, as without a seed.
        let least = CHORD_SPREAD.0 + 1_000;
        let slowest = if apart == QUICK_ROLL {
            QUICK_ROLL_SLOWEST
        } else {
            apart
        };
        let gaps = Gaps {
            quickest: least,
            slowest,
            least,
            most: slowest * 4 / 3,
        };
        let later = roll::placed(keys.len(), apart, gaps, seed);
        let levels = roll::levels_db(&vec![1.0; keys.len()], seed);
        let keys = keys.iter().zip(later).zip(levels);
        keys.map(|((&key, later), own)| Pluck {
            key,
            start: start + later,
            end,
            db: db + own,
        })
        .collect()
    }

    /// The keys of a chord over a tenth, root, fifth and third, or close, that
    /// lie under `ceiling`; an octave lower where the root does not.
    fn keys(&self, (pitch, quality): (u8, Quality), wide: bool, ceiling: u8) -> Vec<u8> {
        let [_, third, fifth, _] = quality;
        let lowest = if wide { LOWEST_WIDE } else { LOWEST_CLOSE };
        let mut bass = root((pitch, quality), lowest);
        if bass > ceiling && bass >= LOWEST_WIDE + 12 {
            bass -= 12;
        }
        let above = if wide {
            [0, fifth, 12 + third]
        } else {
            [0, third, fifth]
        };
        let keys = above.iter().filter(|&&above| !growls(bass, above));
        let keys = keys.map(|above| bass + above);
        keys.filter(|&key| key <= ceiling).collect()
    }

    /// A chord where it changes, let ring, and a figure that rises where the tune
    /// holds a note: `rising` in place of the chord there, else after it.
    fn open(&self, rising: bool, longs: &[Long]) -> Vec<Pluck> {
        let mut plucks = Vec::new();
        for stay in &self.stays() {
            let mut rises = false;
            // Until the figure rises over its strings.
            let mut end = stay.end;
            let within = longs
                .iter()
                .filter(|long| long.next > stay.start && long.start + CHORD_SPREAD.0 < stay.end);
            for long in within {
                // Behind the chord, which rings under it.
                let after = match (rising, long.quarters < HELD) {
                    (true, _) => 0,
                    (false, true) => 1,
                    (false, false) => 2,
                };
                let starts = long.start + CHORD_SPREAD.0 > stay.start;
                if !starts && !rising {
                    continue;
                }
                let from = long.start.max(stay.start) + after * long.step;
                let rose = self.rise(stay.chord, from, long.next.min(stay.end), long);
                if rising && !rose.is_empty() {
                    rises |= from < stay.start + CHORD_SPREAD.0;
                    end = end.min(from);
                }
                plucks.extend(rose);
            }
            if !rises {
                let ceiling = self.ceiling(stay.start, end);
                let keys = self.keys(stay.chord, !rising, ceiling);
                plucks.extend(self.roll(&keys, stay.start, end, SLOW_ROLL, CHORD_DB));
            }
        }
        plucks.sort_by_key(|pluck| (pluck.start, pluck.key));
        // A string struck again was let go before.
        for i in 0..plucks.len() {
            let Pluck { key, start, .. } = plucks[i];
            for before in plucks[..i].iter_mut().rev().take(16) {
                if before.key == key && before.end > start {
                    before.end = start;
                }
            }
        }
        plucks.retain(|pluck| pluck.end > pluck.start);
        plucks
    }

    /// Root, second, third, fifth and on up through the chord from `from` to
    /// `to`, under the tune, and where it rests, under its next note; nothing
    /// where only a note of it fits.
    fn rise(&self, chord: (u8, Quality), from: i64, to: i64, long: &Long) -> Vec<Pluck> {
        let (pitch, [_, third, fifth, _]) = chord;
        let next = self.lowest(long.next, long.next + 1).unwrap_or(127);
        let room = |start: i64| match self.lowest(start, start + long.step) {
            Some(key) => key,
            None => next,
        };
        let mut bass = root(chord, LOWEST_CLOSE);
        if bass + fifth + UNDER_MELODY > room(from) && bass >= LOWEST_WIDE + 12 {
            bass -= 12;
        }
        // A second of the scale, but none a semitone over the root.
        let has_second = self.harmony.key.scale()[usize::from((pitch + 2) % 12)];
        let steps = [(0, true), (2, has_second), (third, true), (fifth, true)];
        let first = steps.iter().filter(|step| step.1).map(|step| step.0);
        let above = (1..6).flat_map(|octave| [0, third, fifth].map(|step| 12 * octave + step));
        let mut start = from;
        let mut plucks = Vec::new();
        for above in first.chain(above).filter(|&above| !growls(bass, above)) {
            let key = bass + above;
            // Half a step is a note cut short by the next of the tune.
            if start + long.step / 2 > to {
                break;
            }
            if key + UNDER_MELODY > room(start) {
                break;
            }
            let rings = if self.sustains { 1 } else { 4 };
            plucks.push(Pluck {
                key,
                start,
                end: (start + rings * long.step).min(to),
                db: RISING_DB,
            });
            start += long.step;
        }
        if plucks.len() < FEWEST {
            plucks.clear();
        }
        plucks
    }

    /// The bass on the first beat of a bar, or half of one, with the chord rolled
    /// over it, and two notes together on the last.
    fn strong_and_weak(&self, division: u8) -> Vec<Pluck> {
        let mut plucks = Vec::new();
        for (i, (span, &chord)) in self.spans.iter().zip(self.chords).enumerate() {
            let (start, end) = (span.start.0, span.end.0);
            let lasts = i128::from(end - start);
            let (parts, weak) = match (span.beats, division) {
                (1, 3) => (3, 2),
                (beats, _) => (beats, beats - 1),
            };
            let last = i + 1 == self.spans.len();
            let weak = (weak > 0 && !last)
                .then(|| start + (lasts * i128::from(weak) / i128::from(parts)) as i64);
            let rings = weak.unwrap_or(end);
            let [_, third, fifth, _] = chord.1;
            let bass = root(chord, LOWEST_WIDE);
            let bass = if bass > self.ceiling(start, rings) && bass >= LOWEST_WIDE + 12 {
                bass - 12
            } else {
                bass
            };
            let within = |keys: &[u8], from: i64, to: i64| {
                let ceiling = self.ceiling(from, to);
                let keys = keys.iter().filter(|&&above| !growls(bass, above));
                let keys = keys.map(|above| bass + above);
                keys.filter(|&key| key <= ceiling).collect::<Vec<u8>>()
            };
            let keys = within(&[0, fifth, 12, 12 + third], start, rings);
            let mut strong = self.roll(&keys, start, rings, QUICK_ROLL, STRONG_DB);
            if let Some(first) = strong.first_mut().filter(|pluck| pluck.key == bass) {
                first.db += BASS_DB - STRONG_DB;
            }
            plucks.extend(strong);
            if let Some(weak) = weak {
                let keys = within(&[fifth, 12], weak, end);
                plucks.extend(self.roll(&keys, weak, end, 0, WEAK_DB));
            }
        }
        plucks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, melody, on, twinkle};
    use crate::arrange::{Chord, ChordKind, Key, Mode, left_hand};
    use crate::{Event, Harp, HarpKind, Instrument, Organ, Variation};

    const FIGURES: [Figure; 3] = [Figure::OpenChords, Figure::Rising, Figure::StrongAndWeak];

    fn harp(kind: HarpKind) -> Instrument {
        Instrument::Harp(Harp::default().kind(kind))
    }

    /// `track` in C major with major chords at given ms.
    fn under(track: Track, bars: &Bars, figure: Figure, chords: &[(i64, u8)]) -> Track {
        let chord = |&(at, root)| (Micros(at * 1000), Chord::new(root, ChordKind::Major));
        let chords = chords.iter().map(chord).collect();
        let harmony = Harmony::new(Key::new(0, Mode::Major), chords);
        left_hand(track, bars, figure, &harmony).unwrap()
    }

    /// The notes of the lower hand.
    fn hand(track: &Track) -> Vec<&TrackNote> {
        let notes = track.events.iter().filter_map(|event| match event {
            Event::Note(note) if note.hand == Hand::Lower => Some(note),
            _ => None,
        });
        notes.collect()
    }

    fn key(note: &TrackNote) -> u8 {
        match note.pitch {
            Pitch::Key(key) => key,
            _ => panic!("{note:?}"),
        }
    }

    /// Key, start and length in ms of the lower hand.
    fn lower(track: &Track) -> Vec<(u8, i64, i64)> {
        let notes = hand(track).into_iter();
        let ms = |note: &TrackNote| (key(note), note.start.0 / 1000, note.length.0 / 1000);
        notes.map(ms).collect()
    }

    #[test]
    fn suits_the_harps() {
        assert_eq!(Figure::usual(&harp(HarpKind::Folk)), Figure::StrongAndWeak);
        assert_eq!(Figure::usual(&harp(HarpKind::Concert)), Figure::OpenChords);
    }

    /// Chords let ring until they change, and from the second beat of a note
    /// that ends a phrase a figure up from the root.
    #[test]
    fn lets_open_chords_ring() {
        let tune = on(
            harp(HarpKind::Folk),
            melody(&[(76, 1), (77, 1), (79, 1), (76, 1), (72, 4)]),
        );
        let played = under(tune, &bars(2, 4), Figure::OpenChords, &[(0, 7), (2000, 0)]);
        assert_eq!(
            lower(&played),
            [
                (43, 0, 2000),
                (50, 60, 1940),
                (59, 120, 1880),
                (36, 2000, 2000),
                (43, 2060, 1940),
                (52, 2120, 880),
                (48, 2500, 1000),
                (50, 2750, 1000),
                (52, 3000, 1000),
                (55, 3250, 750),
                (60, 3500, 500),
                (64, 3750, 250),
            ]
        );
    }

    /// The figure from the start of the note held on, in place of a chord.
    #[test]
    fn rises_under_a_long_note() {
        let tune = on(
            harp(HarpKind::Folk),
            melody(&[(76, 1), (77, 1), (79, 1), (76, 1), (72, 4)]),
        );
        let played = under(tune, &bars(2, 4), Figure::Rising, &[(0, 7), (2000, 0)]);
        let played = lower(&played);
        assert_eq!(
            played[..3],
            [(55, 0, 2000), (59, 60, 1940), (62, 120, 1880)]
        );
        let keys: Vec<(u8, i64)> = played[3..].iter().map(|n| (n.0, n.1)).collect();
        let rising = [48, 50, 52, 55, 60, 64, 67].iter().zip(0..);
        let rising: Vec<(u8, i64)> = rising.map(|(&key, i)| (key, 2000 + 250 * i)).collect();
        assert_eq!(keys, rising);
    }

    #[test]
    fn plays_strong_and_weak_beats() {
        let waltz = on(harp(HarpKind::Folk), melody(&[(76, 3), (79, 3)]));
        let played = under(waltz, &bars(2, 3), Figure::StrongAndWeak, &[(0, 0)]);
        assert_eq!(
            lower(&played),
            [
                (36, 0, 1000),
                (43, 35, 965),
                (48, 70, 930),
                (52, 105, 895),
                (43, 1000, 500),
                (48, 1000, 500),
                // The last chord is held.
                (36, 1500, 1500),
                (43, 1535, 1465),
                (48, 1570, 1430),
                (52, 1605, 1395),
            ]
        );
        // The two on the weak beat sound alike, though the planner lifts one.
        let gains: Vec<f64> = hand(&played).iter().map(|note| note.gain_db).collect();
        let under = amplitude_db(level_under_lead(2));
        assert_eq!(gains[..4], [BASS_DB, STRONG_DB, STRONG_DB, STRONG_DB]);
        assert_eq!(gains[4..6], [WEAK_DB - under, WEAK_DB]);
    }

    /// Another seed rolls the chords anew, each string still a note alone to the
    /// planner, the bass on the beat.
    #[test]
    fn rolls_chords_by_seed() {
        for (figure, slowest) in [(Figure::OpenChords, 60), (Figure::StrongAndWeak, 45)] {
            let play = |seed| {
                let song = on(harp(HarpKind::Folk), twinkle()).seed(seed);
                let song = song.variation(Variation::PerSound);
                let chords = [(0, 0), (2000, 5), (3000, 0), (4000, 7), (7000, 0)];
                under(song, &bars(4, 4), figure, &chords)
            };
            let plain = lower(&play(0));
            let mut shapes = Vec::new();
            for seed in 1..30 {
                let played = play(seed);
                let (played, notes) = (lower(&played), hand(&played).len());
                assert_eq!((notes, played.len()), (plain.len(), plain.len()));
                let first: Vec<i64> = played.iter().take(3).map(|note| note.1).collect();
                assert_eq!(first[0], 0);
                assert!(first.windows(2).all(|w| w[1] - w[0] >= 31), "{first:?}");
                assert!(first[2] <= 3 * slowest, "{first:?}");
                shapes.push(first);
            }
            shapes.sort();
            shapes.dedup();
            assert!(shapes.len() > 20, "{figure:?} {}", shapes.len());
        }
    }

    /// The bass falls on the beat, no low third or tritone sounds, and an organ
    /// rolls nothing.
    #[test]
    fn stays_clear() {
        for figure in FIGURES {
            for instrument in [harp(HarpKind::Folk), Instrument::Organ(Organ::default())] {
                let organ = matches!(instrument, Instrument::Organ(_));
                let song = on(instrument, twinkle());
                let chords = [(0, 0), (2000, 5), (3000, 0), (4000, 7), (7000, 0)];
                let played = lower(&under(song, &bars(4, 4), figure, &chords));
                for at in [0, 2000, 3000, 4000] {
                    assert!(played.iter().any(|n| n.1 == at), "{figure:?} {at}");
                }
                for a in &played {
                    let near = played.iter().filter(|b| (b.1 - a.1).abs() < 200);
                    for b in near.filter(|b| b.0 > a.0 && b.0 < LOWEST_THIRD) {
                        assert!(b.0 - a.0 >= 7, "{figure:?} {a:?} {b:?}");
                    }
                    assert!(!organ || a.1 % 250 == 0, "{figure:?} {a:?}");
                }
            }
        }
    }

    /// Bars whose starts are rounded may leave a microsecond after the tune.
    #[test]
    fn plays_nothing_in_a_sliver_of_a_bar() {
        for figure in FIGURES {
            let mut song = on(harp(HarpKind::Folk), twinkle());
            if let Some(Event::Note(last)) = song.events.last_mut() {
                last.length.0 += 1;
            }
            let played = under(song, &bars(5, 4), figure, &[(0, 0)]);
            assert!(
                hand(&played).iter().all(|n| n.length.0 > 1000),
                "{figure:?}"
            );
        }
    }
}
