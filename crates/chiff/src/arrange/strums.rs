//! A guitar's strums for a tune, by its chords and its metre.

use crate::arrange::error::TuneError;
use crate::arrange::grips::{Grip, gripped, is_equal, two_strings};
use crate::arrange::harmony::Chord;
use crate::arrange::metre::Grid;
use crate::arrange::tune::{Metre, Tune};
use crate::{Direction, TuningTable};

/// One stroke across a guitar's strings, in the ticks of its
/// [`Tune`]: a [`TrackChord`](crate::TrackChord), once they are times.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Strum {
    /// The keys struck, rising.
    pub keys: Vec<u8>,
    pub start: i64,
    /// Until the last of its strings stops: struck again by a later stroke, or
    /// with all of them at the next chord, a caesura or the end of the tune.
    pub length: i64,
    /// Rising for a stroke down from the lowest string, falling for one up.
    pub direction: Direction,
    /// 0 for a stroke on a bar line, less for others.
    pub gain_db: f64,
    /// How strongly every string is struck, for
    /// [`TrackChord::emphasis`](crate::TrackChord::emphasis): 0 on a bar line, less
    /// for softer strokes, which sound duller as well.
    pub emphasis: f64,
}

/// How [`strums()`](crate::arrange::strums()) plays.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Strumming {
    /// The tick of the first stroke at the earliest, below 0 to play before the
    /// tune: at most 100 000 quarter notes from its start.
    pub from: i64,
    /// What the guitar is tuned to. In any but equal temperament only two strings
    /// are struck, as [`grip()`](crate::arrange::grip()) says.
    pub tuning: TuningTable,
}

impl Default for Strumming {
    /// From the start of the tune, in equal temperament.
    fn default() -> Strumming {
        Strumming {
            from: 0,
            tuning: TuningTable::equal(),
        }
    }
}

impl Strumming {
    pub fn from(self, from: i64) -> Strumming {
        Strumming { from, ..self }
    }

    pub fn tuning(self, tuning: TuningTable) -> Strumming {
        Strumming { tuning, ..self }
    }
}

/// Which strings of a grip a stroke strikes.
#[derive(Clone, Copy)]
enum Strings {
    All,
    /// The four highest, for a weak stroke down.
    Upper,
    /// The three highest, for one up.
    Treble,
}

/// A stroke of a bar: the eighth it is on, and its level.
struct Stroke {
    eighth: i64,
    strings: Strings,
    gain_db: f64,
}

const fn all(eighth: i64, gain_db: f64) -> Stroke {
    let strings = Strings::All;
    Stroke {
        eighth,
        strings,
        gain_db,
    }
}

const fn down(eighth: i64, gain_db: f64) -> Stroke {
    let strings = Strings::Upper;
    Stroke {
        eighth,
        strings,
        gain_db,
    }
}

const fn up(eighth: i64, gain_db: f64) -> Stroke {
    let strings = Strings::Treble;
    Stroke {
        eighth,
        strings,
        gain_db,
    }
}

const THREE_FOUR: &[Stroke] = &[all(0, 0.0), down(2, -2.6), down(4, -3.1), up(5, -4.7)];
const SIX_EIGHT: &[Stroke] = &[all(0, 0.0), up(2, -3.7), down(3, -1.3), up(5, -3.7)];
const FOUR_FOUR: &[Stroke] = &[
    all(0, 0.0),
    down(2, -2.9),
    up(3, -3.3),
    up(5, -3.7),
    down(6, -1.9),
    up(7, -3.3),
];
/// With a chord that changes in the middle.
const FOUR_FOUR_CHANGING: &[Stroke] = &[
    all(0, 0.0),
    down(2, -2.9),
    up(3, -3.7),
    all(4, -0.7),
    down(6, -2.5),
    up(7, -3.3),
];

/// On the beats and between them, in other metres.
const ON_BEAT: f64 = -2.2;
const OFF_BEAT: f64 = -3.9;

/// A chord that changes between bar line and beat, and one on a beat or off it.
const CHANGE_IN_BAR: f64 = -0.7;
const CHANGE_ON_BEAT: f64 = -1.4;

/// A chord of a chant that goes on into the next phrase.
const STRUCK_AGAIN: f64 = -1.4;

/// How much more gently a stroke is struck for each dB it is softer. By ear.
const GENTLER: f64 = 0.04;

/// The emphasis of a stroke at `gain_db`, in steps of 0.05, so that a song needs
/// few clips.
fn gentler(gain_db: f64) -> f64 {
    (gain_db * GENTLER * 20.0).round() / 20.0
}

/// The strokes written so far, in any order, one at a tick at most.
struct Strokes<'a> {
    /// Each chord's start and grip.
    changes: &'a [(i64, Grip)],
    /// The strokes start from here on and end before there.
    within: core::ops::Range<i64>,
    /// None in equal temperament.
    tuning: Option<&'a TuningTable>,
    strums: Vec<Strum>,
}

impl Strokes<'_> {
    /// Strikes the chord at `tick`, before the first that one.
    fn strike(&mut self, tick: i64, strings: Strings, gain_db: f64) {
        if !self.within.contains(&tick) {
            return;
        }
        let begun = self.changes.partition_point(|change| change.0 <= tick);
        let grip = &self.changes[begun.saturating_sub(1)].1;
        let keys = match (self.tuning, strings) {
            (Some(tuning), _) => two_strings(&grip.keys, tuning),
            (None, Strings::All) => grip.keys.clone(),
            (None, Strings::Upper) => grip.highest(4).to_vec(),
            (None, Strings::Treble) => grip.highest(3).to_vec(),
        };
        self.strums.push(Strum {
            keys,
            start: tick,
            length: 0,
            direction: match strings {
                Strings::Treble => Direction::Falling,
                _ => Direction::Rising,
            },
            gain_db,
            emphasis: gentler(gain_db),
        });
    }

    fn strike_bar(&mut self, grid: &Grid, tune: &Tune, (start, end): (i64, i64), last: i64) {
        let eighth = tune.quarter / 2;
        let lasts = grid.between(start, end);
        let metre = grid.metre_at(start);
        let strokes = if metre == Metre::new(3, 4) {
            THREE_FOUR
        } else if metre == Metre::new(6, 8) {
            SIX_EIGHT
        } else if grid.bar_at(start) == 8 * eighth {
            let middle = grid.moved(start, 4 * eighth);
            let changes = self
                .changes
                .binary_search_by_key(&middle, |change| change.0);
            if changes.is_ok() {
                FOUR_FOUR_CHANGING
            } else {
                FOUR_FOUR
            }
        } else {
            return self.strike_beats(grid, eighth, (start, lasts), last);
        };
        for stroke in strokes {
            let tick = grid.moved(start, stroke.eighth * eighth);
            if stroke.eighth * eighth >= lasts || tick > last {
                break;
            }
            self.strike(tick, stroke.strings, stroke.gain_db);
        }
    }

    /// Down on each beat and up after it, on its second half or last third,
    /// where that is no shorter than a sixteenth.
    fn strike_beats(&mut self, grid: &Grid, eighth: i64, (start, lasts): (i64, i64), last: i64) {
        let beat = grid.beat_at(start);
        let up = if grid.is_compound(start) {
            beat / 3 * 2
        } else {
            beat / 2
        };
        // A bar may be far longer than the tune.
        let mut at = grid.between(start, self.within.start).max(0) / beat * beat;
        while at < lasts {
            let tick = grid.moved(start, at);
            if tick > last {
                break;
            }
            if grid.is_bar_line(tick) {
                self.strike(tick, Strings::All, 0.0);
            } else {
                self.strike(tick, Strings::Upper, ON_BEAT);
            }
            let between = grid.moved(tick, up);
            if beat % eighth == 0 && between <= last {
                self.strike(between, Strings::Treble, OFF_BEAT);
            }
            at += beat;
        }
    }
}

/// See [`strums()`](crate::arrange::strums()).
pub(super) fn strummed(
    tune: &Tune,
    chords: &[(i64, Chord)],
    strumming: &Strumming,
) -> Result<Vec<Strum>, TuneError> {
    tune.check()?;
    tune.check_from(strumming.from)?;
    let (Some(first), Some(last)) = (tune.notes.first(), tune.notes.last()) else {
        return Ok(Vec::new());
    };
    let end = tune.end.unwrap_or(last.end());
    let grid = tune.chant.is_none().then(|| tune.grid(tune.downbeat));

    let mut chords = chords.to_vec();
    if let Some(grid) = &grid {
        for chord in &mut chords {
            chord.0 = grid.moved(chord.0, 0);
        }
    }
    chords.sort_by_key(|chord| chord.0);
    // Of chords on one tick the last given sounds.
    chords.reverse();
    chords.dedup_by_key(|chord| chord.0);
    chords.reverse();
    let Some(&(first_chord, _)) = chords.first() else {
        return Ok(Vec::new());
    };
    let grips = gripped(&chords.iter().map(|chord| chord.1).collect::<Vec<_>>());
    let changes: Vec<(i64, Grip)> = chords.iter().map(|chord| chord.0).zip(grips).collect();

    let mut from = strumming.from;
    if grid
        .as_ref()
        .is_none_or(|grid| first_chord > grid.bar_line_from(first.start))
    {
        from = from.max(first_chord);
    }
    let mut strokes = Strokes {
        changes: &changes,
        within: from..end,
        tuning: (!is_equal(&strumming.tuning)).then_some(&strumming.tuning),
        strums: Vec::new(),
    };
    for &(tick, _) in &changes {
        let weight = grid.as_ref().map_or(1.0, |grid| grid.weight(tick));
        let gain_db = match weight {
            1.0.. => 0.0,
            0.5.. => CHANGE_IN_BAR,
            _ => CHANGE_ON_BEAT,
        };
        strokes.strike(tick, Strings::All, gain_db);
    }
    if let Some(grid) = &grid {
        for bar in grid.bars(from, last.start.min(end - 1) + 1) {
            strokes.strike_bar(grid, tune, bar, last.start);
        }
    } else {
        let next = tune.notes.windows(2).filter(|pair| pair[0].phrase_end);
        for start in next.map(|pair| pair[1].start) {
            strokes.strike(start, Strings::All, STRUCK_AGAIN);
        }
    }

    // Stable, so that where a chord changes its stroke comes first.
    let mut strums = strokes.strums;
    strums.sort_by_key(|strum| strum.start);
    strums.dedup_by_key(|strum| strum.start);
    // Where each key is struck next.
    let mut again = [end; 128];
    for strum in strums.iter_mut().rev() {
        let change = changes.partition_point(|change| change.0 <= strum.start);
        let change = changes.get(change).map_or(end, |change| change.0);
        let struck = strum.keys.iter().map(|&key| again[usize::from(key)]);
        let rings = struck.max().unwrap_or(end).min(change);
        let stops = grid
            .as_ref()
            .map_or(rings, |grid| grid.sounds_until(strum.start, rings));
        strum.length = stops - strum.start;
        for &key in &strum.keys {
            again[usize::from(key)] = strum.start;
        }
    }
    Ok(strums)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::harmony::ChordKind;
    use crate::arrange::strums;
    use crate::arrange::tune::{Chant, TuneNote};

    const Q: i64 = 480;
    const E: i64 = Q / 2;
    const C: Chord = Chord {
        root: 0,
        kind: ChordKind::Major,
        bass: None,
    };
    const G: Chord = Chord {
        root: 7,
        kind: ChordKind::Major,
        bass: None,
    };

    /// `count` notes of `length` from `start` on.
    fn tune(start: i64, count: i64, length: i64) -> Tune {
        let notes = (0..count).map(|i| TuneNote::new(60, start + i * length, length));
        Tune::new(notes.collect(), Q)
    }

    fn plain(tune: &Tune, chords: &[(i64, Chord)]) -> Vec<Strum> {
        strums(tune, chords, &Strumming::default()).unwrap()
    }

    /// The strokes from `from` up to `to`: ticks after it, and `true` for down.
    fn strokes(strums: &[Strum], from: i64, to: i64) -> Vec<(i64, bool)> {
        let within = strums.iter().filter(|s| (from..to).contains(&s.start));
        within
            .map(|s| (s.start - from, s.direction == Direction::Rising))
            .collect()
    }

    #[test]
    fn strums_each_metre_its_own_way() {
        let waltz = [(0, true), (Q, true), (2 * Q, true), (5 * E, false)];
        let jig = [(0, true), (2 * E, false), (3 * E, true), (5 * E, false)];
        let four = [
            (0, true),
            (Q, true),
            (3 * E, false),
            (5 * E, false),
            (6 * E, true),
            (7 * E, false),
        ];
        let two = [(0, true), (E, false), (Q, true), (3 * E, false)];
        for (metre, bar, pattern) in [
            (Metre::new(3, 4), 3 * Q, &waltz[..]),
            (Metre::new(6, 8), 3 * Q, &jig),
            (Metre::new(4, 4), 4 * Q, &four),
            (Metre::new(2, 2), 4 * Q, &four),
            (Metre::new(2, 4), 2 * Q, &two),
        ] {
            let strums = plain(&tune(0, 24, Q).metre(metre), &[(0, C)]);
            for at in [0, bar] {
                assert_eq!(strokes(&strums, at, at + bar), pattern, "{metre:?}");
            }
            assert!(strums.iter().all(|s| s.gain_db <= 0.0));
            assert_eq!((strums[0].gain_db, strums[0].keys.len()), (0.0, 5));
            assert!(strums[1].gain_db < 0.0 && strums[1].keys.len() < 5);
        }
        for beats in [9, 12] {
            let strums = plain(&tune(0, 24, Q).metre(Metre::new(beats, 8)), &[(0, C)]);
            let bar = i64::from(beats) * E;
            let beat = |at| [(at, true), (at + 2 * E, false)];
            let pattern: Vec<_> = (0..bar).step_by(3 * E as usize).flat_map(beat).collect();
            assert_eq!(strokes(&strums, 0, bar), pattern);
            assert_eq!(strokes(&strums, bar, 2 * bar), pattern);
        }
        let sixteenths = tune(0, 4, Q / 4).metre(Metre::new(3, 16));
        let strums = plain(&sixteenths, &[(0, C)]);
        let down = |i| (i * Q / 4, true);
        assert_eq!(strokes(&strums, 0, Q), [0, 1, 2, 3].map(down));
    }

    /// A softer stroke is struck more gently, one at 0 dB as it is.
    #[test]
    fn strikes_softer_strokes_more_gently() {
        let strums = plain(&tune(0, 6, Q).metre(Metre::new(3, 4)), &[(0, C)]);
        let struck: Vec<_> = strums.iter().map(|s| s.emphasis).collect();
        // The last note is only struck as it starts.
        assert_eq!(struck, [0.0, -0.1, -0.1, -0.2, 0.0, -0.1, -0.1]);
    }

    #[test]
    fn follows_the_metre_where_it_changes() {
        let turn = tune(0, 12, Q)
            .metre(Metre::new(3, 4))
            .metre_changes(vec![(6 * Q, Metre::new(6, 8))]);
        let strums = plain(&turn, &[(0, C)]);
        assert_eq!(strokes(&strums, 0, 3 * Q)[1], (Q, true));
        assert_eq!(strokes(&strums, 6 * Q, 9 * Q)[1], (Q, false));
    }

    #[test]
    fn strikes_each_change_of_chord() {
        let song = tune(0, 8, Q);
        let strums = plain(
            &song,
            &[(2 * Q, G), (0, C), (4 * Q + E / 2, C), (7 * Q + E, G)],
        );
        assert_eq!(strokes(&strums, 0, 4 * Q)[3], (2 * Q, true));
        let at = |tick| strums.iter().find(|s| s.start == tick).unwrap();
        assert_eq!((at(0).keys[0] % 12, at(2 * Q).keys[0] % 12), (0, 7));
        assert_eq!((at(2 * Q).gain_db, at(4 * Q).gain_db), (-0.7, 0.0));
        assert_eq!(at(4 * Q).keys[0] % 12, 7);
        assert_eq!(
            (at(4 * Q + E / 2).gain_db, at(4 * Q + E / 2).keys.len()),
            (-1.4, 5)
        );
        // After the start of the last note.
        assert_eq!((at(7 * Q + E).start, at(7 * Q + E).length), (7 * Q + E, E));
        // The last given of two.
        let both = plain(&song, &[(0, C), (0, G)]);
        assert_eq!(both, plain(&song, &[(0, G)]));
    }

    #[test]
    fn rings_until_its_strings_are_struck_again() {
        let strums = plain(&tune(0, 8, Q), &[(0, C), (4 * Q, G)]);
        let bar: Vec<_> = strums.iter().take(6).map(|s| (s.start, s.length)).collect();
        // The whole grip rings to the next chord, as nothing strikes its lowest
        // string before; a stroke up only until the next stroke.
        let lengths = [
            (0, 4 * Q),
            (Q, 2 * Q),
            (3 * E, Q),
            (5 * E, E),
            (3 * Q, Q),
            (7 * E, E),
        ];
        assert_eq!(bar, lengths);
        // Struck again as a whole by the next bar.
        let strums = plain(&tune(0, 8, Q), &[(0, C)]);
        assert_eq!((strums[0].keys.len(), strums[0].length), (5, 4 * Q));
        assert_eq!(strums[6].start, 4 * Q);
    }

    #[test]
    fn stops_at_a_chord_or_a_caesura() {
        let mut song = tune(0, 4, Q);
        song.notes.extend(tune(6 * Q, 4, Q).notes);
        let song = song.caesuras(vec![(4 * Q, 2 * Q)]).end(11 * Q);
        let strums = plain(&song, &[(0, C), (4 * Q, G)]);
        let (before, after): (Vec<_>, Vec<_>) = strums.iter().partition(|s| s.start < 4 * Q);
        let end = |s: &&Strum| s.start + s.length;
        assert_eq!(before.iter().map(end).max(), Some(4 * Q));
        assert_eq!(after.iter().map(end).max(), Some(11 * Q));
        assert_eq!(after[0].start, 6 * Q);
        let last = strums.last().unwrap();
        assert_eq!((last.start, last.length), (9 * Q, 2 * Q));
        assert_eq!(
            strums.iter().find(|s| s.start == 6 * Q).unwrap().keys[0],
            43
        );
    }

    #[test]
    fn starts_where_it_is_asked_to() {
        let song = tune(3 * Q, 9, Q);
        let chords = [(4 * Q, C), (8 * Q, G)];
        let early = Strumming::default().from(-2 * Q);
        let strums = strums(&song, &chords, &early).unwrap();
        assert_eq!(strums[0].start, -3 * E);
        let grip = grips(&strums, 4 * Q);
        assert!(
            strums
                .iter()
                .take_while(|s| s.start < 4 * Q)
                .all(|s| { s.keys.iter().all(|key| grip.contains(key)) })
        );
        let from_start: Vec<Strum> = strums.into_iter().filter(|s| s.start >= 0).collect();
        assert_eq!(from_start, plain(&song, &chords));
        // A chord later than the first bar line of what is sung.
        assert_eq!(plain(&song, &[(5 * Q, C)])[0].start, 5 * Q);
    }

    fn grips(strums: &[Strum], tick: i64) -> Vec<u8> {
        strums
            .iter()
            .find(|s| s.start == tick)
            .unwrap()
            .keys
            .clone()
    }

    /// The same strokes as in equal temperament.
    #[test]
    fn strikes_two_strings_in_other_tunings() {
        let song = tune(0, 12, Q);
        let chords = [(0, C), (4 * Q, G), (6 * Q, C)];
        let mut offsets = [0.0; 12];
        offsets[7] = -20.0;
        let tuned = Strumming::default().tuning(TuningTable::twelve(offsets));
        let two = strums(&song, &chords, &tuned).unwrap();
        let whole = plain(&song, &chords);
        assert_eq!(two.len(), whole.len());
        for (two, whole) in two.iter().zip(&whole) {
            assert_eq!(two.keys.len(), 2);
            let of = |s: &Strum| (s.start, s.direction, s.gain_db);
            assert_eq!(of(two), of(whole));
        }
        // Both strings are struck by every stroke.
        for pair in two.windows(2) {
            assert_eq!(pair[0].start + pair[0].length, pair[1].start);
        }
        // C with E, as its fifth is sour; G with B, as is that.
        assert_eq!(
            (&two[0].keys[..], &grips(&two, 4 * Q)[..]),
            (&[48, 52][..], &[43, 47][..])
        );
    }

    #[test]
    fn strikes_the_chords_and_phrases_of_a_chant() {
        let mut chant = tune(Q, 11, Q).chant(Chant::default());
        for at in [2, 4, 6, 10] {
            chant.notes[at].phrase_end = true;
        }
        let strums = plain(&chant, &[(5 * Q, C), (6 * Q, G)]);
        let of = |s: &Strum| (s.start / Q, s.length / Q, s.keys[0] % 12, s.gain_db);
        assert_eq!(
            strums.iter().map(of).collect::<Vec<_>>(),
            [(5, 1, 0, 0.0), (6, 2, 7, 0.0), (8, 4, 7, -1.4)]
        );
        assert!(strums.iter().all(|s| s.keys.len() > 4));
        assert!(strums.iter().all(|s| s.direction == Direction::Rising));
    }

    #[test]
    fn takes_any_input() {
        let song = tune(0, 4, Q);
        assert_eq!(plain(&song, &[]), []);
        assert_eq!(plain(&tune(0, 0, Q), &[(0, C)]), []);
        let far = [(i64::MIN, C), (i64::MAX, G)];
        assert_eq!(plain(&song, &far), plain(&song, &[(0, C)]));
        for beats in [1, 5, u32::MAX] {
            for unit in [1, 4, 7, 16] {
                let song = song.clone().metre(Metre::new(beats, unit));
                assert!(!plain(&song.downbeat(Q), &[(0, C)]).is_empty());
            }
        }
        let from = 100_001 * Q;
        for from in [from, -from] {
            let far = Strumming::default().from(from);
            assert_eq!(
                strums(&song, &[(0, C)], &far),
                Err(TuneError::From { from })
            );
        }
        let wrong = strums(&tune(0, 1, -1), &[(0, C)], &Strumming::default());
        assert_eq!(wrong, Err(TuneError::Note { at: 0 }));
    }
}
