//! Chords for a tune in a key given: a few of the mode's own, by how well they
//! hold its notes and how they follow each other. The weights are set by hand,
//! none of them fitted.

use crate::harmony::{Chord, ChordKind, Key, Mode};
use crate::metre::{Grid, Metre, lasting};

/// A tune as a score writes it, one note at a time, for [`chords()`]. Its times
/// are ticks from its start.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tune {
    /// In order, none starting before the end of the one before it.
    pub notes: Vec<TuneNote>,
    /// Ticks of a quarter note: a multiple of 4, at most 2^20.
    pub quarter: i64,
    /// Where the tune ends, with any rest after its last note, whose end it is
    /// if not given.
    pub end: Option<i64>,
    pub metre: Metre,
    /// A bar line: 0, or the first after an upbeat.
    pub downbeat: i64,
    /// Where the metre changes, in order. Bars as long go on, others start anew
    /// there.
    pub metre_changes: Vec<(i64, Metre)>,
    /// Silences outside the bars, as between two verses: where each starts and
    /// how long it is.
    pub caesuras: Vec<(i64, i64)>,
    /// Set for chant, which has no bars: nothing of them is read then.
    pub chant: Option<Chant>,
}

impl Tune {
    /// A tune in 4/4 from tick 0 on.
    pub fn new(notes: Vec<TuneNote>, quarter: i64) -> Tune {
        Tune {
            notes,
            quarter,
            end: None,
            metre: Metre::default(),
            downbeat: 0,
            metre_changes: Vec::new(),
            caesuras: Vec::new(),
            chant: None,
        }
    }

    pub fn end(self, end: i64) -> Tune {
        Tune {
            end: Some(end),
            ..self
        }
    }

    pub fn metre(self, metre: Metre) -> Tune {
        Tune { metre, ..self }
    }

    pub fn downbeat(self, downbeat: i64) -> Tune {
        Tune { downbeat, ..self }
    }

    pub fn metre_changes(self, metre_changes: Vec<(i64, Metre)>) -> Tune {
        Tune {
            metre_changes,
            ..self
        }
    }

    pub fn caesuras(self, caesuras: Vec<(i64, i64)>) -> Tune {
        Tune { caesuras, ..self }
    }

    pub fn chant(self, chant: Chant) -> Tune {
        Tune {
            chant: Some(chant),
            ..self
        }
    }

    fn is_valid(&self) -> bool {
        if !(4..=1 << 20).contains(&self.quarter) || self.quarter % 4 != 0 {
            return false;
        }
        let longest = LONGEST * self.quarter;
        let time = |tick: i64| (0..=longest).contains(&tick);
        let mut before = 0;
        self.notes.iter().all(|note| {
            let follows = note.start >= before && time(note.start) && time(note.length);
            before = note.start.saturating_add(note.length);
            follows
        }) && time(before)
            && self.end.is_none_or(|end| end >= before && time(end))
            && (-longest..=longest).contains(&self.downbeat)
            && self.metre_changes.iter().all(|change| time(change.0))
            && self.metre_changes.is_sorted_by_key(|change| change.0)
            && self.caesuras.iter().all(|c| time(c.0) && time(c.1))
    }
}

/// The longest tune, in quarter notes: hours of music.
const LONGEST: i64 = 100_000;

/// A note of a [`Tune`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuneNote {
    /// As a MIDI note.
    pub key: u8,
    pub start: i64,
    pub length: i64,
    /// Whether a phrase ends with it; the last note of a tune ends one anyway.
    pub phrase_end: bool,
}

impl TuneNote {
    pub fn new(key: u8, start: i64, length: i64) -> TuneNote {
        TuneNote {
            key,
            start,
            length,
            phrase_end: false,
        }
    }

    /// The same note at the end of a phrase.
    pub fn phrase_end(self) -> TuneNote {
        TuneNote {
            phrase_end: true,
            ..self
        }
    }

    fn end(&self) -> i64 {
        self.start + self.length
    }
}

/// What is known of a chant.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chant {
    /// Where its neumes start, in any order; a chord changes nowhere else. Not
    /// given, it may at any note.
    pub neumes: Option<Vec<i64>>,
}

impl Chant {
    pub fn neumes(self, neumes: Vec<i64>) -> Chant {
        Chant {
            neumes: Some(neumes),
        }
    }
}

/// Chords to accompany `tune` in `key`, each from its tick until the next one's:
/// what a [`Harmony`](crate::Harmony) takes, once its ticks are times.
///
/// Each bar has one chord, or two, half a bar each, where that fits its notes
/// clearly better; one that goes on is not repeated. An upbeat before the first
/// bar line has none, nor has a first bar that starts with a rest. The chords are
/// triads of the mode and, in major and minor, the dominant seventh. The tune
/// tends to start and close on the tonic.
///
/// A [`Chant`] has few chords, after the accompaniments of the Solesmes
/// tradition: they change where a neume starts, rather at the start of a phrase,
/// and the other notes pass. In minor it has none of the raised seventh.
///
/// The same tune and key give the same chords. There are none without notes or
/// where the tune is not as [`Tune`] says.
pub fn chords(tune: &Tune, key: Key) -> Vec<(i64, Chord)> {
    if tune.notes.is_empty() || !tune.is_valid() {
        return Vec::new();
    }
    match &tune.chant {
        Some(chant) => under_chant(&tune.notes, tune.quarter, key, chant.neumes.as_deref()),
        None => in_bars(tune, key),
    }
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

/// Whether `choice` leads to the final tonic: the dominant, in the modes with a
/// minor seventh and a major sixth the chord on the seventh too.
fn closes(choice: &Choice, mode: Mode) -> bool {
    choice.degree == 5 || choice.degree == 7 && matches!(mode, Mode::Dorian | Mode::Mixolydian)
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

/// What is left of the strength of a place in the bar for the notes of a span:
/// below 1, its strong places count less and its other notes more.
const STRENGTH: f64 = 0.25;

/// How well `chord` holds what sounds of `notes` from `start` to `end`, 1 for all
/// of it.
fn fit(chord: Chord, notes: &[TuneNote], grid: &Grid, start: i64, end: i64) -> f64 {
    let (mut held, mut against, mut all) = (0.0, 0.0, 0.0);
    for note in notes {
        if note.end() <= start || note.start >= end {
            continue;
        }
        let sounding = note.end().min(end) - note.start.max(start);
        let weight = if note.start >= start {
            grid.weight_of_note(note.start, sounding).powf(STRENGTH)
                * lasting(sounding, grid.beat_at(note.start))
        } else {
            grid.weight(start).powf(STRENGTH) * lasting(sounding, grid.beat())
        };
        all += weight;
        match holds(chord, note.key) {
            Ok(()) => held += weight,
            Err(clash) => against += weight * clash,
        }
    }
    if all == 0.0 {
        return 0.5;
    }
    (held - against) / all
}

/// How well one chord has to fit a bar to stay alone in it, and how much better
/// two have to.
const FITS_A_BAR: f64 = 0.78;
const BETTER_IN_HALVES: f64 = 0.22;

/// A bar or half of one, with the notes of the bar.
struct Span<'a> {
    start: i64,
    end: i64,
    notes: &'a [TuneNote],
    closes_phrase: bool,
    closes_tune: bool,
}

fn in_bars(tune: &Tune, key: Key) -> Vec<(i64, Chord)> {
    let grid = Grid::new(
        tune.quarter,
        tune.metre,
        tune.downbeat,
        &tune.metre_changes,
        &tune.caesuras,
    );
    let choices = choices(key);
    let spans = spans(tune, &grid, &choices);
    let fits = |span: &Span, choice: &Choice| {
        let mut score = fit(choice.chord, span.notes, &grid, span.start, span.end) + choice.prior;
        let tonic = choice.degree == 1;
        if tonic && span.start == spans[0].start {
            score += 0.25;
        }
        if span.closes_tune && tonic {
            score += 0.35;
        }
        if span.closes_phrase && !span.closes_tune {
            score += match choice.degree {
                1 => 0.12,
                5 => 0.08,
                _ => 0.0,
            };
        }
        score
    };
    let follows = |span: &Span, from: &Choice, to: &Choice| {
        let cadence = span.closes_tune && to.degree == 1 && closes(from, key.mode);
        step(from, to, key.mode) + if cadence { 0.20 } else { 0.0 }
    };
    let path = best_path(&spans, &choices, fits, follows);
    changes(spans.iter().map(|span| span.start), path)
}

/// The bars of `tune` with notes, in halves where one chord does not do.
fn spans<'a>(tune: &'a Tune, grid: &Grid, choices: &[Choice]) -> Vec<Span<'a>> {
    let notes = &tune.notes[..];
    let (first, last) = (notes[0], notes[notes.len() - 1]);
    let end = tune.end.unwrap_or(last.end());
    let bars = grid.bars(first.start, end);
    let mut spans = Vec::new();
    let mut from = 0;
    for (i, &(start, bar_end)) in bars.iter().enumerate() {
        if i == 0 && bars.len() > 1 && first.start > start {
            continue;
        }
        let stop = bar_end.min(end);
        from += notes[from..]
            .iter()
            .take_while(|n| n.end() <= start)
            .count();
        let sounding = notes[from..].iter().take_while(|n| n.start < stop).count();
        if sounding == 0 {
            continue;
        }
        let with_last = from + sounding == notes.len();
        let notes = &notes[from..from + sounding];
        let bar = Span {
            start,
            end: stop,
            notes,
            closes_phrase: with_last || notes.iter().any(|n| n.phrase_end),
            closes_tune: with_last,
        };
        let best = |start, end| {
            let fits = choices
                .iter()
                .map(|choice| fit(choice.chord, notes, grid, start, end));
            fits.fold(f64::NEG_INFINITY, f64::max)
        };
        let full = grid.bar_at(start);
        let halved = full % (tune.quarter / 2) == 0 && grid.between(start, stop) >= full;
        let middle = grid.moved(start, full / 2);
        let whole = if halved { best(start, stop) } else { 1.0 };
        if whole < FITS_A_BAR
            && (best(start, middle) + best(middle, stop)) / 2.0 - whole >= BETTER_IN_HALVES
        {
            let ends = |n: &TuneNote| n.phrase_end && n.start < middle && n.end() <= middle;
            spans.push(Span {
                end: middle,
                closes_phrase: notes.iter().any(ends),
                closes_tune: false,
                ..bar
            });
            spans.push(Span {
                start: middle,
                ..bar
            });
        } else {
            spans.push(bar);
        }
    }
    spans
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
        let chords = chords(tune, Key::new(tonic, mode));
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
        let song = quarters(&[67, 71, 74, 71, 72, 76, 79, 76, 65, 69, 65, 62, 67]);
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
        assert_eq!(chords(&tune(&plain), key).len(), 3);
    }

    #[test]
    fn moves_with_the_key() {
        let keys = [60, 64, 67, 64, 62, 65, 69, 65, 67, 71, 74, 71, 60];
        let low = chords(&quarters(&keys), Key::new(0, Mode::Major));
        let high = chords(&quarters(&keys.map(|k| k + 5)), Key::new(5, Mode::Major));
        let raised = low
            .iter()
            .map(|(tick, c)| (*tick, Chord::new((c.root + 5) % 12, c.kind)));
        assert_eq!(raised.collect::<Vec<_>>(), high);
        assert_eq!(
            chords(&quarters(&keys), Key::new(240, Mode::Major)),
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
    fn has_no_chords_for_what_is_no_tune() {
        let song = quarters(&[60, 64, 67, 60]);
        let none = |tune: Tune| assert_eq!(chords(&tune, Key::new(0, Mode::Major)), [], "{tune:?}");
        assert!(!chords(&song, Key::new(0, Mode::Major)).is_empty());
        none(quarters(&[]));
        for quarter in [0, -4, 2, 6, 1 << 21, i64::MIN] {
            none(Tune {
                quarter,
                ..song.clone()
            });
        }
        none(song.clone().end(3 * Q));
        none(song.clone().end(i64::MAX));
        none(song.clone().downbeat(i64::MIN));
        none(song.clone().caesuras(vec![(1, i64::MAX)]));
        none(
            song.clone()
                .metre_changes(vec![(2 * Q, Metre::new(3, 4)), (Q, Metre::new(2, 4))]),
        );
        for (start, length) in [
            (0, Q),
            (-1, 1),
            (4 * Q, -1),
            (i64::MAX, 1),
            (4 * Q, i64::MAX),
        ] {
            let mut song = song.clone();
            song.notes.push(TuneNote::new(60, start, length));
            none(song);
        }
    }
}
