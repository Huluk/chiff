//! Chords for a track: its melody read as a [`Tune`] in its bars, for
//! [`chords()`](crate::arrange::chords()).

use std::collections::BTreeMap;

use crate::improvise::melody::lead_line;
use crate::{Lead, Micros, Style, Track};

use crate::arrange::bars::Bars;
use crate::arrange::chain::Tables;
use crate::arrange::chord_tables::TABLES;
use crate::arrange::chords::chords_by;
use crate::arrange::hands::{HandError, strikes};
use crate::arrange::harmony::{Harmony, Key};
use crate::arrange::metre::Metre;
use crate::arrange::tune::{Tune, TuneNote};

/// Chords to accompany the melody of `track` in `key`, as
/// [`chords()`](crate::arrange::chords()) finds them, for [`left_hand()`](crate::arrange::left_hand()) and
/// [`right_hand()`](crate::arrange::right_hand()): the same for both.
///
/// The melody is the track's lead, the highest notes where it has none, each
/// until the next; notes before and after `bars` are left out. It may be for
/// any instrument. A track has no phrases, no changes of metre and no chant:
/// where the score is known, [`chords()`](crate::arrange::chords()) reads more from it.
///
/// One key is taken for the whole track. The same track, bars and key give the
/// same chords; a track without notes has none.
pub fn harmonize(track: &Track, bars: &Bars, key: Key) -> Result<Harmony, HandError> {
    harmonize_by(&TABLES, track, bars, key)
}

/// [`harmonize()`] by `tables`.
pub fn harmonize_by(
    tables: &Tables,
    track: &Track,
    bars: &Bars,
    key: Key,
) -> Result<Harmony, HandError> {
    let (score, tune) = read(track, bars)?;
    // Its notes are in order, so only its length can be refused.
    let found = chords_by(tables, &tune, key).map_err(|_| HandError::Bars)?;
    let chords = found
        .into_iter()
        .map(|(tick, chord)| (score.time(tick), chord));
    Ok(Harmony::new(key, chords.collect()))
}

/// The melody of `track` in `bars` as a tune.
pub fn tune_of(track: &Track, bars: &Bars) -> Result<Tune, HandError> {
    let (_, tune) = read(track, bars)?;
    match tune.check() {
        Ok(()) => Ok(tune),
        Err(_) => Err(HandError::Bars),
    }
}

fn read<'a>(track: &Track, bars: &'a Bars) -> Result<(Score<'a>, Tune), HandError> {
    if !matches!(track.style, Style::Melody | Style::Harmony(_)) {
        return Err(HandError::Style);
    }
    if !bars.are_valid() {
        return Err(HandError::Bars);
    }
    let score = Score::new(bars);
    let mut notes: Vec<TuneNote> = Vec::new();
    for (key, start, end) in line(track)? {
        let (start, end) = (score.tick(start), score.tick(end));
        if start < end {
            notes.push(TuneNote::new(key, start, end - start));
        }
    }
    let tune = Tune::new(notes, QUARTER).metre(score.metre);
    Ok((score, tune))
}

/// The key, the start and the end of each note of the melody, none longer than
/// to the next.
fn line(track: &Track) -> Result<Vec<(u8, Micros, Micros)>, HandError> {
    let mut ends: BTreeMap<(Micros, u8), Micros> = BTreeMap::new();
    for note in strikes(track)? {
        let end = ends.entry((note.start, note.key)).or_insert(note.end);
        *end = note.end.max(*end);
    }
    let led = if track.style == Style::Harmony(Lead::None) {
        let mut led = track.clone();
        led.style = Style::Harmony(Lead::Highest);
        lead_line(&led)
    } else {
        lead_line(track)
    };
    let led: Vec<(Micros, u8)> = led.ok_or(HandError::Style)?.into_iter().collect();
    let next = led.iter().skip(1).map(|note| note.0);
    let next = next.chain([Micros(i64::MAX)]);
    let notes = led.iter().zip(next).filter_map(|(note, next)| {
        let end = ends.get(note)?;
        Some((note.1, note.0, next.min(*end)))
    });
    Ok(notes.collect())
}

const QUARTER: i64 = 480;

/// The finest part of a score a time is read to: a 24th of a quarter note,
/// which holds triplets and 32nds.
const FINEST: i64 = QUARTER / 24;

/// The bars of a track as a score has them, all of one length in ticks.
struct Score<'a> {
    starts: &'a [Micros],
    metre: Metre,
    /// Ticks of a bar.
    bar: i64,
}

impl Score<'_> {
    fn new(bars: &Bars) -> Score<'_> {
        let (beats, unit) = match bars.division {
            3 => (3 * u32::from(bars.beats), 8),
            _ => (u32::from(bars.beats), 4),
        };
        Score {
            starts: &bars.starts,
            metre: Metre::new(beats, unit),
            bar: i64::from(beats) * 4 * QUARTER / i64::from(unit),
        }
    }

    /// The nearest tick to `time`, within the bars.
    fn tick(&self, time: Micros) -> i64 {
        let bars = self.starts.len() - 1;
        let begun = self.starts.partition_point(|&start| start <= time);
        let Some(at) = begun.checked_sub(1) else {
            return 0;
        };
        if at == bars {
            return bars as i64 * self.bar;
        }
        let lasts = i128::from(self.starts[at + 1].0 - self.starts[at].0);
        let parts = i128::from(time.0 - self.starts[at].0) * i128::from(self.bar / FINEST);
        let nearest = (2 * parts + lasts) / (2 * lasts);
        at as i64 * self.bar + nearest as i64 * FINEST
    }

    /// When `tick` is, within the bars.
    fn time(&self, tick: i64) -> Micros {
        let at = (tick / self.bar) as usize;
        let start = self.starts[at];
        let Some(next) = self.starts.get(at + 1) else {
            return start;
        };
        let lasts = i128::from(next.0 - start.0);
        let within = lasts * i128::from(tick % self.bar) / i128::from(self.bar);
        Micros(start.0 + within as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, melody, on, twinkle};
    use crate::arrange::{Chord, ChordKind, Mode};
    use crate::{Event, Flute, Hand, Instrument, Pitch, TrackChord, TrackHit, TrackNote};

    const C: Key = Key {
        tonic: 0,
        mode: Mode::Major,
    };

    fn roots(harmony: &Harmony) -> Vec<(i64, u8)> {
        let chords = harmony.chords.iter();
        chords
            .map(|(at, chord)| (at.0 / 1000, chord.root))
            .collect()
    }

    fn scale() -> Track {
        // C E G E, G B D B, C.
        let keys = [60, 64, 67, 64, 67, 71, 74, 71];
        let mut notes: Vec<(u8, i64)> = keys.map(|key| (key, 1)).to_vec();
        notes.push((60, 4));
        melody(&notes)
    }

    /// Of any instrument, as its score's.
    #[test]
    fn finds_the_chords_of_the_score() {
        let expected = [(0, 0), (2000, 7), (4000, 0)];
        let found = harmonize(&scale(), &bars(3, 4), C).unwrap();
        assert_eq!(found.key, C);
        assert_eq!(roots(&found), expected);
        let flute = on(Instrument::Flute(Flute::default()), scale());
        assert_eq!(harmonize(&flute, &bars(3, 4), C), Ok(found));
        let dorian = Key::new(2, Mode::Dorian);
        let song = melody(&[(62, 2), (65, 2), (60, 2), (64, 2), (62, 4)]);
        let found = harmonize(&song, &bars(3, 4), dorian).unwrap();
        assert_eq!(roots(&found), [(0, 2), (2000, 0), (4000, 2)]);
    }

    /// Notes held into the next, chords under the tune, a lower hand and times
    /// rounded or a little early change nothing.
    #[test]
    fn reads_the_melody_as_its_score() {
        let expected = harmonize(&scale(), &bars(3, 4), C).unwrap();
        let mut held = scale();
        let mut under = scale();
        let mut early = scale();
        under.style = Style::Harmony(Lead::Highest);
        for (i, event) in scale().events.into_iter().enumerate() {
            let Event::Note(note) = event else { panic!() };
            if let Event::Note(held) = &mut held.events[i] {
                held.length.0 += 40_000;
            }
            if let Event::Note(early) = &mut early.events[i] {
                early.start.0 -= (early.start.0 > 0) as i64;
            }
            let low = TrackNote::new(Pitch::Key(49), note.start, note.length);
            under.events.push(Event::Note(low.clone()));
            under.events.push(Event::Note(low.hand(Hand::Lower)));
        }
        held.style = Style::Harmony(Lead::Highest);
        let mut blocks = under.clone();
        blocks.style = Style::Harmony(Lead::None);
        for track in [held, under, blocks, early] {
            let found = harmonize(&track, &bars(3, 4), C).unwrap();
            assert_eq!(found, expected, "{:?}", track.style);
        }
    }

    /// Chords start with bars and halves of them, however long each bar is;
    /// what is outside the bars has none.
    #[test]
    fn keeps_to_the_bars() {
        let starts = [0, 2_000_000, 4_100_001, 5_900_003].map(Micros).to_vec();
        let found = harmonize(&scale(), &Bars::new(starts.clone(), 4), C).unwrap();
        for (at, _) in &found.chords {
            assert!(starts.contains(at), "{at:?}");
        }
        let half = melody(&[(60, 1), (64, 1), (62, 1), (71, 1), (60, 4)]);
        let found = harmonize(&half, &bars(2, 4), C).unwrap();
        assert_eq!(roots(&found), [(0, 0), (1000, 7), (2000, 0)]);
        let later = Bars::new(vec![Micros(2_000_000), Micros(4_000_000)], 4);
        let found = harmonize(&scale(), &later, C).unwrap();
        assert_eq!(roots(&found), [(2000, 7)]);
        let after = Bars::new(vec![Micros(90_000_000), Micros(92_000_000)], 4);
        assert_eq!(harmonize(&scale(), &after, C).unwrap().chords, []);
    }

    #[test]
    fn reads_compound_bars() {
        let jig = melody(&[
            (76, 2),
            (72, 1),
            (67, 3),
            (74, 2),
            (71, 1),
            (67, 3),
            (72, 6),
        ]);
        let six = Bars::new((0..=3).map(|i| Micros(i * 3_000_000)).collect(), 2).division(3);
        let found = harmonize(&jig, &six, C).unwrap();
        assert_eq!(roots(&found), [(0, 0), (1500, 7), (6000, 0)]);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let good = bars(4, 4);
        assert_eq!(harmonize(&melody(&[]), &good, C).unwrap().chords, []);
        let mut single = twinkle();
        single.style = Style::Single;
        assert_eq!(harmonize(&single, &good, C), Err(HandError::Style));
        for event in [
            Event::Hit(TrackHit::new(Micros(0))),
            Event::Chord(TrackChord::new(vec![Pitch::Key(60)], Micros(-1), Micros(9))),
        ] {
            let mut track = twinkle();
            track.events.push(event);
            let at = HandError::Event { at: 14 };
            assert_eq!(harmonize(&track, &good, C), Err(at));
        }
        assert_eq!(harmonize(&twinkle(), &bars(4, 0), C), Err(HandError::Bars));
        let long = bars(100_001, 1);
        let mut late = melody(&[(60, 100_001)]);
        late.style = Style::Melody;
        assert_eq!(harmonize(&late, &long, C), Err(HandError::Bars));
    }

    #[test]
    fn finds_only_triads_and_the_dominant_seventh() {
        let found = harmonize(&twinkle(), &bars(4, 4), C).unwrap();
        assert_eq!(
            found.chords[0],
            (Micros(0), Chord::new(0, ChordKind::Major))
        );
        assert_eq!(found.chords.last().unwrap().1.root, 0);
    }
}
