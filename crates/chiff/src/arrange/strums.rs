//! A guitar's strums for a tune, by its chords and its metre.

use crate::arrange::error::TuneError;
use crate::arrange::grips::{Grip, gripped, is_equal, two_strings};
use crate::arrange::harmony::Chord;
use crate::arrange::metre::Grid;
use crate::arrange::strum_styles::{Pattern, Strings, StrumStyle};
use crate::arrange::tune::Tune;
use crate::{Direction, Micros, PalmMute, Pitch, Spread, TrackChord, TuningTable};

/// One stroke across a guitar's strings, in the ticks of its
/// [`Tune`]: a [`TrackChord`] by [`Strum::track_chord`], once they are times.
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
    /// 0 for a whole chord on a bar line, less for others. A bass string alone is softer than
    /// a chord, as it would else be struck far harder than any string of one.
    pub gain_db: f64,
    /// How strongly every string is struck, for
    /// [`TrackChord::emphasis`](crate::TrackChord::emphasis): 0 on a bar line, less
    /// for softer strokes, which sound duller as well.
    pub emphasis: f64,
    /// How firmly the palm rests on the strings, for
    /// [`TrackChord::palm_mute`]: off but for the muted strokes of
    /// [`StrumStyle::Rock`].
    pub palm_mute: PalmMute,
    /// [`Spread::Natural`] for a stroke across the strings, offsets of 0 for strings
    /// plucked at once, for [`TrackChord::spread`].
    pub spread: Spread,
}

impl Strum {
    /// The stroke as an event of a track of [`Style::Strums`](crate::Style::Strums):
    /// from `start`, held `length`, which are its ticks as times, and otherwise as it
    /// says.
    pub fn track_chord(&self, start: Micros, length: Micros) -> TrackChord {
        let pitches = self.keys.iter().copied().map(Pitch::Key).collect();
        TrackChord::new(pitches, start, length)
            .direction(self.direction)
            .gain_db(self.gain_db)
            .emphasis(vec![self.emphasis; self.keys.len()])
            .palm_mute(self.palm_mute)
            .spread(self.spread.clone())
    }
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
    /// The pattern of the strokes. [`Chant`](crate::arrange::Chant) has no bars and is
    /// struck alike in every style.
    pub style: StrumStyle,
}

impl Default for Strumming {
    /// From the start of the tune, in equal temperament, as [`StrumStyle::Folk`].
    fn default() -> Strumming {
        Strumming {
            from: 0,
            tuning: TuningTable::equal(),
            style: StrumStyle::Folk,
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

    pub fn style(self, style: StrumStyle) -> Strumming {
        Strumming { style, ..self }
    }
}

/// A chord that changes between bar line and beat, and one on a beat or off it.
const CHANGE_IN_BAR: f64 = -0.7;
const CHANGE_ON_BEAT: f64 = -1.4;

/// A chord of a chant that goes on into the next phrase.
const STRUCK_AGAIN: f64 = -1.4;

/// How far a bass string alone is over its share of the whole chord, in dB: the thumb's
/// notes lead, but are strings of the same guitar. By judgement.
const THUMB: f64 = 3.0;

/// The level of one string alone, where a chord of `strings` is at 0 dB. A chord is as
/// loud as one note, so each of its strings has only its share of that.
fn alone(strings: usize) -> f64 {
    let share = -10.0 * (strings as f64).log10();
    ((share + THUMB).min(0.0) * 10.0).round() / 10.0
}

/// How much more gently a stroke is struck for each dB it is softer. By ear.
const GENTLER: f64 = 0.04;

/// The emphasis of a stroke at `gain_db`, in steps of 0.05, so that a song needs
/// few clips.
fn gentler(gain_db: f64) -> f64 {
    (gain_db * GENTLER * 20.0).round() / 20.0
}

/// A stroke of the tune, before its keys are known.
struct Struck {
    tick: i64,
    strings: Strings,
    gain_db: f64,
}

/// The strokes written so far, in any order; of those at one tick the first counts.
struct Strokes<'a> {
    pattern: &'static Pattern,
    /// Each chord's start and grip.
    changes: &'a [(i64, Grip)],
    /// The strokes start from here on and end before there.
    within: core::ops::Range<i64>,
    /// None in equal temperament.
    tuning: Option<&'a TuningTable>,
    struck: Vec<Struck>,
}

impl Strokes<'_> {
    fn strike(&mut self, tick: i64, strings: Strings, gain_db: f64) {
        if self.within.contains(&tick) {
            self.struck.push(Struck {
                tick,
                strings,
                gain_db,
            });
        }
    }

    /// The stroke with the keys of the chord at its tick, before the first those of
    /// that one. It has no length yet.
    fn strum(&self, struck: &Struck) -> Strum {
        let &Struck {
            tick,
            strings,
            gain_db,
        } = struck;
        let begun = self.changes.partition_point(|change| change.0 <= tick);
        let (since, grip) = &self.changes[begun.saturating_sub(1)];
        let two = self.tuning.map(|tuning| two_strings(&grip.keys, tuning));
        let keys = two.as_deref().unwrap_or(&grip.keys);
        let highest = |count: usize| match two {
            Some(_) => keys,
            None => grip.highest(count),
        };
        let bass = &keys[..1];
        let whole = keys.len();
        let fifth = [grip.fifth()];
        let keys = match strings {
            Strings::All => keys.to_vec(),
            Strings::Upper => highest(4).to_vec(),
            Strings::Treble | Strings::Plucked => highest(3).to_vec(),
            Strings::Muted => keys[..keys.len().min(3)].to_vec(),
            Strings::Bass => bass.to_vec(),
            Strings::Fifth | Strings::FifthBelow if *since == tick || two.is_some() => {
                bass.to_vec()
            }
            Strings::Fifth => fifth.to_vec(),
            Strings::FifthBelow => vec![fifth[0].min(bass[0])],
            Strings::Pinched => {
                let mut keys = [bass, highest(3)].concat();
                keys.dedup();
                keys
            }
        };
        Strum {
            spread: match strings {
                Strings::Plucked | Strings::Pinched => Spread::Offsets(vec![Micros(0); keys.len()]),
                _ => Spread::Natural,
            },
            keys,
            start: tick,
            length: 0,
            direction: match strings {
                Strings::Treble => Direction::Falling,
                _ => Direction::Rising,
            },
            gain_db: if strings.is_alone() {
                gain_db + alone(whole)
            } else {
                gain_db
            },
            emphasis: gentler(gain_db),
            palm_mute: match strings {
                Strings::Muted => PalmMute::USUAL,
                _ => PalmMute::OFF,
            },
        }
    }

    fn strike_bar(&mut self, grid: &Grid, tune: &Tune, (start, end): (i64, i64), last: i64) {
        let eighth = tune.quarter / 2;
        let lasts = grid.between(start, end);
        let middle = grid.moved(start, 4 * eighth);
        let changes = self
            .changes
            .binary_search_by_key(&middle, |change| change.0);
        let begun = self.changes.partition_point(|change| change.0 <= start);
        let since = self.changes[begun.saturating_sub(1)].0;
        let place = (start, tune.downbeat, since);
        let bar = self.pattern.bar(grid, place, tune.quarter, changes.is_ok());
        let Some((strokes, part)) = bar else {
            return self.strike_beats(grid, eighth, (start, lasts), last);
        };
        for stroke in strokes {
            let tick = grid.moved(start, stroke.part * part);
            if stroke.part * part >= lasts || tick > last {
                break;
            }
            self.strike(tick, stroke.strings, stroke.gain_db);
        }
    }

    /// On each beat and between them.
    fn strike_beats(&mut self, grid: &Grid, eighth: i64, (start, lasts): (i64, i64), last: i64) {
        let beat = grid.beat_at(start);
        let between = self.pattern.off_beat(beat, grid.is_compound(start), eighth);
        // A bar may be far longer than the tune.
        let mut at = grid.between(start, self.within.start).max(0) / beat * beat;
        while at < lasts {
            let tick = grid.moved(start, at);
            if tick > last {
                break;
            }
            let (strings, gain_db) = self.pattern.on_beat(at / beat, grid.is_bar_line(tick));
            self.strike(tick, strings, gain_db);
            for &(by, (strings, gain_db)) in &between {
                let tick = grid.moved(tick, by);
                if tick <= last {
                    self.strike(tick, strings, gain_db);
                }
            }
            at += beat;
        }
    }

    /// Strikes each new chord, where no stroke of the style with its bass does.
    fn strike_changes(&mut self, grid: Option<&Grid>) {
        let mut changes = Vec::new();
        for &(tick, _) in self.changes {
            // They are in order still, one at a tick.
            let struck = self.struck.binary_search_by_key(&tick, |s| s.tick);
            if !self.pattern.plain && struck.is_ok_and(|at| self.struck[at].strings.has_bass()) {
                continue;
            }
            let gain_db = match grid.map_or(1.0, |grid| grid.weight(tick)) {
                1.0.. => 0.0,
                0.5.. => CHANGE_IN_BAR,
                _ => CHANGE_ON_BEAT,
            };
            changes.push((tick, gain_db));
        }
        let before = core::mem::take(&mut self.struck);
        for (tick, gain_db) in changes {
            self.strike(tick, self.pattern.whole, gain_db);
        }
        self.struck.extend(before);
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
        pattern: strumming.style.pattern(),
        changes: &changes,
        within: from..end,
        tuning: (!is_equal(&strumming.tuning)).then_some(&strumming.tuning),
        struck: Vec::new(),
    };
    if let Some(grid) = &grid {
        for bar in grid.bars(from, last.start.min(end - 1) + 1) {
            strokes.strike_bar(grid, tune, bar, last.start);
        }
        strokes.strike_changes(Some(grid));
    } else {
        strokes.pattern = StrumStyle::Folk.pattern();
        let next = tune.notes.windows(2).filter(|pair| pair[0].phrase_end);
        for start in next.map(|pair| pair[1].start) {
            strokes.strike(start, Strings::All, STRUCK_AGAIN);
        }
        strokes.strike_changes(None);
    }

    // Stable, so that where a chord changes its stroke comes first.
    strokes.struck.sort_by_key(|struck| struck.tick);
    strokes.struck.dedup_by_key(|struck| struck.tick);
    // A song does not end on a bass or a muted stroke.
    if !strokes.pattern.plain
        && let Some(last) = strokes.struck.last_mut()
    {
        last.strings = strokes.pattern.whole;
    }
    let struck = strokes.struck.iter();
    let mut strums: Vec<Strum> = struck.map(|struck| strokes.strum(struck)).collect();
    // Where each key is struck next.
    let mut again = [end; 128];
    // Where the palm comes down next, on all strings.
    let mut palm = end;
    for strum in strums.iter_mut().rev() {
        let change = changes.partition_point(|change| change.0 <= strum.start);
        let change = changes.get(change).map_or(end, |change| change.0);
        let struck = strum.keys.iter().map(|&key| again[usize::from(key)]);
        let mut rings = struck.max().unwrap_or(end).min(change);
        if strum.palm_mute == PalmMute::OFF {
            rings = rings.min(palm);
        } else {
            palm = strum.start;
        }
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
    use crate::arrange::tune::{Chant, Metre, TuneNote};
    use crate::{Event, Guitar, Instrument, Session, Style, Track};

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
            (
                Metre::new(3, 8),
                3 * E,
                &waltz.map(|(at, down)| (at / 2, down)),
            ),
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

    fn styled(tune: &Tune, chords: &[(i64, Chord)], style: StrumStyle) -> Vec<Strum> {
        strums(tune, chords, &Strumming::default().style(style)).unwrap()
    }

    /// Each stroke up to `to`: its eighth and its keys.
    fn keys(strums: &[Strum], to: i64) -> Vec<(i64, &[u8])> {
        let before = strums.iter().filter(|s| s.start < to);
        before.map(|s| (s.start / E, &s.keys[..])).collect()
    }

    #[test]
    fn strikes_the_bass_and_then_the_chord() {
        let style = StrumStyle::BassAndStrum;
        let upper = &[52, 55, 60, 64][..];
        let strums = styled(&tune(0, 8, Q), &[(0, C)], style);
        // The fifth is below the C, on a string its grip leaves out.
        let bar = [(0, &[48][..]), (2, upper), (4, &[43]), (6, upper)];
        assert_eq!(keys(&strums, 4 * Q), bar);
        // The bass rings under the chord.
        assert_eq!((strums[0].length, strums[1].length), (4 * Q, 2 * Q));
        // A new chord has its own bass, also in the middle of a bar; G holds its fifth.
        let strums = styled(&tune(0, 12, Q), &[(0, C), (2 * Q, G), (4 * Q, G)], style);
        let bass: Vec<_> = strums.iter().filter(|s| s.keys.len() == 1).collect();
        let bass: Vec<_> = bass.iter().map(|s| (s.start / Q, s.keys[0])).collect();
        assert_eq!(
            bass,
            [(0, 48), (2, 43), (4, 43), (6, 50), (8, 43), (10, 50)]
        );
        // One on a weak beat is struck whole.
        let strums = styled(&tune(0, 8, Q), &[(0, C), (Q, G)], style);
        assert_eq!((strums[1].start, strums[1].keys.len()), (Q, 6));
        // In a waltz the bass alternates from bar to bar, anew with each chord.
        let waltz = tune(0, 21, Q).metre(Metre::new(3, 4));
        let strums = styled(&waltz, &[(0, C), (9 * Q, G), (17 * Q, C)], style);
        let bar = [(0, &[48][..]), (2, upper), (4, upper)];
        assert_eq!(keys(&strums, 3 * Q), bar);
        let basses = (0..6).map(|bar| strums.iter().find(|s| s.start == bar * 3 * Q));
        let basses: Vec<_> = basses.map(|s| s.unwrap().keys.clone()).collect();
        assert_eq!(basses, [[48], [43], [48], [43], [50], [43]]);
        let jig = tune(0, 6, Q).metre(Metre::new(6, 8));
        let bar = [(0, &[48][..]), (2, upper), (3, &[43]), (5, upper)];
        assert_eq!(keys(&styled(&jig, &[(0, C)], style), 3 * Q), bar);
    }

    /// 3 dB over its share of the whole chord, in every style and of any grip.
    #[test]
    fn strikes_a_string_alone_softer_than_a_chord() {
        for (style, later) in [
            (StrumStyle::BassAndStrum, -1.0),
            (StrumStyle::BossaNova, -1.0),
            (StrumStyle::Habanera, -2.5),
        ] {
            // The grip of C has five strings, that of G six.
            for (chord, bass) in [(C, -4.0), (G, -4.8)] {
                let strums = styled(&tune(0, 16, Q), &[(0, chord)], style);
                let alone = strums.iter().filter(|s| s.keys.len() == 1);
                let alone: Vec<_> = alone.map(|s| (s.gain_db, s.emphasis)).collect();
                // The bossa nova starts on a chord, its first bass is a later one.
                let first = [(bass, 0.0), (bass + later, gentler(later))];
                let first = &first[usize::from(style == StrumStyle::BossaNova)..];
                let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
                let same = alone.iter().zip(first);
                assert!(
                    same.clone().all(|(a, b)| near(a.0, b.0) && near(a.1, b.1)),
                    "{style:?} {alone:?}"
                );
            }
        }
        // Where the chord is two strings only, one is nearly as loud as both.
        let mut offsets = [0.0; 12];
        offsets[7] = -20.0;
        let how = Strumming::default().style(StrumStyle::BassAndStrum);
        let how = how.tuning(TuningTable::twelve(offsets));
        let strums = strums(&tune(0, 8, Q), &[(0, C)], &how).unwrap();
        assert_eq!((strums[0].keys.len(), strums[0].gain_db), (1, 0.0));
    }

    #[test]
    fn plays_three_eighths_as_a_waltz() {
        let chords = [(0, C), (9 * Q, G), (17 * Q, C)];
        let halved = chords.map(|(tick, chord)| (tick / 2, chord));
        for style in STYLES {
            let quarters = styled(&tune(0, 21, Q).metre(Metre::new(3, 4)), &chords, style);
            let eighths = styled(&tune(0, 21, E).metre(Metre::new(3, 8)), &halved, style);
            let of = |s: &Strum, by| (s.start * by, s.length * by, s.keys.clone(), s.gain_db);
            let quarters: Vec<_> = quarters.iter().map(|s| of(s, 1)).collect();
            let eighths: Vec<_> = eighths.iter().map(|s| of(s, 2)).collect();
            assert_eq!(eighths, quarters, "{style:?}");
        }
    }

    #[test]
    fn mutes_the_strokes_between_the_accents() {
        let open = |strums: &[Strum], to| -> Vec<_> {
            let open = strums.iter().filter(|s| s.palm_mute == PalmMute::OFF);
            let open = open.filter(|s| s.start < to).map(|s| s.start / E);
            open.collect()
        };
        let rock =
            |metre, chords: &[_]| styled(&tune(0, 24, Q).metre(metre), chords, StrumStyle::Rock);
        for (metre, bar, accents) in [
            (Metre::new(4, 4), 4 * Q, &[2, 6][..]),
            (Metre::new(2, 2), 4 * Q, &[2, 6]),
            (Metre::new(3, 4), 3 * Q, &[2, 4]),
            (Metre::new(6, 8), 3 * Q, &[3]),
            (Metre::new(2, 4), 2 * Q, &[2]),
        ] {
            let strums = rock(metre, &[(0, C)]);
            assert_eq!(open(&strums, bar), accents, "{metre:?}");
            let every: Vec<_> = strums.iter().map(|s| s.start).collect();
            let eighths: Vec<_> = (0..=46).map(|i| i * E).collect();
            assert_eq!(every, eighths, "{metre:?}");
            assert!(strums.iter().all(|s| s.direction == Direction::Rising));
            assert_eq!((strums[0].keys.len(), strums[2].length % E), (3, 0));
        }
        let strums = rock(Metre::default(), &[(0, C), (4 * Q, G)]);
        // The palm that comes down stops the open strings; muted ones ring on.
        assert_eq!((strums[2].keys.len(), strums[2].length), (5, E));
        // A new chord on a muted stroke stays muted, the last stroke is not.
        assert_eq!(
            (strums[8].palm_mute, strums[8].keys[0]),
            (PalmMute::USUAL, 43)
        );
        let last = strums.last().unwrap();
        assert_eq!(
            (last.palm_mute, last.keys.len(), last.length),
            (PalmMute::OFF, 6, 2 * E)
        );
    }

    #[test]
    fn plucks_a_bossa_nova_in_two_bars() {
        let style = StrumStyle::BossaNova;
        let chord = &[55, 60, 64][..];
        let bars = [
            (0, &[48, 55, 60, 64][..]),
            (3, chord),
            (4, &[43]),
            (6, chord),
            (8, &[48]),
            (10, chord),
            (12, &[43]),
            (13, chord),
        ];
        let song = tune(0, 16, Q);
        let strums = styled(&song, &[(0, C)], style);
        assert_eq!(keys(&strums, 8 * Q), bars);
        for strum in &strums {
            let at_once = Spread::Offsets(vec![Micros(0); strum.keys.len()]);
            let one = strum.keys.len() == 1;
            assert_eq!(strum.spread, if one { Spread::Natural } else { at_once });
        }
        // G has its lowest string in the bass already: the thumb stays there.
        let low = styled(&song, &[(0, G)], style);
        assert_eq!((low[2].start, &low[2].keys[..]), (2 * Q, &[43][..]));
        // Which bar is which does not hang on where the guitar starts.
        let early = Strumming::default().style(style).from(-4 * Q);
        let early = super::super::strums(&song, &[(0, C)], &early).unwrap();
        assert_eq!(early[1].start, -4 * Q + 2 * E);
        assert_eq!(keys(&early[4..], 8 * Q), bars);
        // In 2/4 the same in sixteenths.
        let two = tune(0, 8, Q).metre(Metre::new(2, 4));
        let two = styled(&two, &[(0, C)], style);
        let starts: Vec<_> = two.iter().take(8).map(|s| s.start / (E / 2)).collect();
        assert_eq!(starts, bars.map(|bar| bar.0));
    }

    #[test]
    fn plucks_a_habanera_over_its_bass() {
        let style = StrumStyle::Habanera;
        let chord = &[48, 55, 60, 64][..];
        let bar = [(0, &[48][..]), (3, &[43]), (4, chord), (6, &[43])];
        let four = styled(&tune(0, 8, Q), &[(0, C)], style);
        assert_eq!(keys(&four, 4 * Q), bar);
        // In 2/4 the same in sixteenths.
        let sixteenth = |strums: &[Strum]| -> Vec<_> {
            let bar = strums.iter().filter(|s| s.start < 2 * Q);
            bar.map(|s| (s.start / (E / 2), s.keys.clone())).collect()
        };
        let two = tune(0, 8, Q).metre(Metre::new(2, 4));
        let bar = bar.map(|(at, keys)| (at, keys.to_vec()));
        assert_eq!(sixteenth(&styled(&two, &[(0, C)], style)), bar);
        // A chord that is new on the second beat comes with its own bass.
        let changed = sixteenth(&styled(&two, &[(0, C), (Q, G)], style));
        assert_eq!(changed[2].0, 4);
        assert_eq!((changed[2].1[0], changed[2].1.len()), (43, 4));
        assert_eq!(changed[3], (6, vec![50]));
        // In other metres a bass on each beat and the chord after it.
        let three = styled(&tune(0, 6, Q).metre(Metre::new(3, 4)), &[(0, C)], style);
        let (bass, fifth, chord) = (&[48][..], &[43][..], &[55, 60, 64][..]);
        let bar = [
            (0, bass),
            (1, chord),
            (2, fifth),
            (3, chord),
            (4, bass),
            (5, chord),
        ];
        assert_eq!(keys(&three, 3 * Q), bar);
    }

    #[test]
    fn strums_a_jig_in_threes() {
        for beats in [6, 9, 12] {
            let song = tune(0, 24, Q).metre(Metre::new(beats, 8));
            let strums = styled(&song, &[(0, C)], StrumStyle::Jig);
            let bar = i64::from(beats) * E;
            let down = [true, false, true].into_iter().cycle();
            let pattern: Vec<_> = (0..bar).step_by(E as usize).zip(down).collect();
            assert_eq!(strokes(&strums, 0, bar), pattern);
            assert_eq!(strokes(&strums, bar, 2 * bar), pattern);
            // The beats are the strong ones.
            let level = |i: usize| strums[i].gain_db;
            assert!(level(3) > level(2) && level(2) > level(1));
        }
        for metre in [Metre::new(4, 4), Metre::new(3, 4), Metre::new(2, 4)] {
            let song = tune(0, 24, Q).metre(metre);
            let chords = [(0, C), (2 * Q, G)];
            let strums = styled(&song, &chords, StrumStyle::Jig);
            let folk = plain(&song, &chords);
            // All but the last, which is the whole chord.
            let of = |s: &Strum| (s.start, s.keys.clone(), s.direction, s.gain_db);
            let but_last = |strums: &[Strum]| -> Vec<_> {
                strums[..strums.len() - 1].iter().map(of).collect()
            };
            assert_eq!(but_last(&strums), but_last(&folk));
        }
    }

    #[test]
    fn strikes_every_beat_calmly() {
        let strums = styled(&tune(0, 8, Q), &[(0, C)], StrumStyle::Calm);
        let bar = [0, 1, 2, 3].map(|beat| (beat * Q, true));
        assert_eq!(strokes(&strums, 0, 4 * Q), bar);
        let jig = tune(0, 6, Q).metre(Metre::new(6, 8));
        let strums = styled(&jig, &[(0, C)], StrumStyle::Calm);
        assert_eq!(strokes(&strums, 0, 3 * Q), [(0, true), (3 * E, true)]);
    }

    const STYLES: [StrumStyle; 7] = [
        StrumStyle::Folk,
        StrumStyle::Jig,
        StrumStyle::Calm,
        StrumStyle::BassAndStrum,
        StrumStyle::Rock,
        StrumStyle::BossaNova,
        StrumStyle::Habanera,
    ];

    /// Whatever the metre, the chords and the tuning, a guitar can play each track.
    #[test]
    fn plays_every_style() {
        let mut offsets = [0.0; 12];
        offsets[7] = -20.0;
        let half = Chord::new(11, ChordKind::HalfDiminished);
        let chords = [(0, C), (2 * Q, G), (5 * Q, half), (7 * Q + E, C.bass(4))];
        for style in STYLES {
            for (beats, unit) in [
                (4, 4),
                (3, 4),
                (2, 4),
                (6, 8),
                (5, 4),
                (7, 8),
                (3, 16),
                (1, 1),
            ] {
                for tuning in [TuningTable::equal(), TuningTable::twelve(offsets)] {
                    let song = tune(0, 12, Q).metre(Metre::new(beats, unit));
                    let how = Strumming::default().style(style).tuning(tuning);
                    let strums = strums(&song, &chords, &how).unwrap();
                    for (tick, chord) in &chords {
                        let new = strums.iter().find(|s| s.start == *tick).unwrap();
                        let bass = chord.bass.unwrap_or(chord.root);
                        assert_eq!(new.keys[0] % 12, bass, "{style:?} {beats}/{unit} {tick}");
                    }
                    assert!(strums.windows(2).all(|pair| pair[0].start < pair[1].start));
                    assert!(strums.last().unwrap().keys.len() > 1);
                    let time = |ticks: i64| Micros(ticks * 1000);
                    let events = strums.iter().map(|s| {
                        assert!(s.length > 0 && s.keys.is_sorted_by(|a, b| a < b));
                        Event::Chord(s.track_chord(time(s.start), time(s.length)))
                    });
                    let guitar = Instrument::Guitar(Guitar::default());
                    let track = Track::new(guitar, Style::Strums, events.collect());
                    Session::new(48_000).unwrap().plan(&track).unwrap();
                }
            }
        }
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
        for style in STYLES {
            assert_eq!(styled(&chant, &[(5 * Q, C), (6 * Q, G)], style), strums);
        }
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
