//! A left hand made up under a melody: which chords go with it, and the
//! figure that plays them.
//!
//! The chords are the likeliest of a hidden Markov model whose tables are
//! counted from the songs of the OpenScore Lieder Corpus (see `CREDITS.md`):
//! which notes singers sing over which chord, and which chord follows
//! which. The figures are common ones of the left hands there, but for that
//! of a hymn, whose voices are led in `voices.rs`, and the bass line that moves, of
//! `bass.rs`.

use crate::instrument::{HarpKind, Instrument, InstrumentKind};
use crate::plan::bass::{Place, Tonality, line};
use crate::plan::hands::{Strike, strikes_of};
use crate::plan::harmony::level_under_lead;
use crate::plan::track::{Event, Hand, Lead, Pitch, Style, Track, TrackNote};
use crate::plan::voices::{Voices, lead};
use crate::renderer::MAX_NOTE;
use crate::time::Micros;

/// The bars of a piece, to make up a left hand in
/// ([`crate::improvise_left_hand`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bars {
    /// Where each bar starts, and at last where the last one ends: at least
    /// two, each later than the one before, none before 0.
    pub starts: Vec<Micros>,
    /// Beats in a bar, 1 to 16.
    pub beats: u8,
    /// Notes the figures divide a beat into: 2, or 3 in a compound metre.
    pub division: u8,
}

impl Bars {
    /// Bars of `beats` beats from `starts` on, the last of them the end of
    /// the last bar, each beat divided in two: of 4/4, 4 beats.
    pub fn new(starts: Vec<Micros>, beats: u8) -> Bars {
        Bars {
            starts,
            beats,
            division: 2,
        }
    }

    /// Notes a beat is divided into, 1 to 4: 3 in 6/8, whose bars have two
    /// beats.
    pub fn division(self, division: u8) -> Bars {
        Bars { division, ..self }
    }

    pub(crate) fn are_valid(&self) -> bool {
        self.starts.len() >= 2
            && self.starts[0].0 >= 0
            && self.starts.windows(2).all(|w| w[0] < w[1])
            && (1..=16).contains(&self.beats)
            && (1..=4).contains(&self.division)
    }

    /// Whether a chord may change within a bar, at its middle: in bars of
    /// four beats and compound ones of two or four.
    fn halved(&self) -> bool {
        self.beats == 4 || self.division == 3 && self.beats == 2
    }
}

/// How a left hand plays its chords ([`crate::improvise_left_hand`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Figure {
    /// Broken, upwards from the bass and back, a note for each division of
    /// a beat, which rings on until the chord changes, on an organ until the
    /// next note.
    #[default]
    Broken,
    /// The bass on the first beat, the chord on the others. The bass rings
    /// on until the chord changes, on an organ for its beat.
    BassAndChords,
    /// Struck together and held until the chord changes.
    Held,
    /// In three voices, bass, tenor and alto, as in a hymn: held until the
    /// chord changes and led to the next by small steps. An organ's bass is
    /// the pedal's.
    Hymn,
    /// A bass line alone, a note a beat and two on the last beat of a bar
    /// and before the last chord, in a compound metre one for each division.
    MovingBass,
    /// Root, fifth and octave, one after another, never a third: the open
    /// chords of a folk harp, which go with a tune in any mode and need no
    /// string retuned. They rise at the start of the chord, in a bar of
    /// three beats a note a beat; from then on a fifth or an octave a beat.
    /// Each rings on until the chord changes, on an organ until the next
    /// note; the last chord is open too.
    OpenFifths,
}

impl Figure {
    /// The figure that suits `instrument`: a hymn on the organ, whose notes
    /// do not fade, a moving bass on the harpsichord, open fifths on the
    /// folk harp, else a broken chord.
    pub fn usual(instrument: &Instrument) -> Figure {
        match instrument.kind() {
            InstrumentKind::Organ => Figure::Hymn,
            InstrumentKind::Harpsichord => Figure::MovingBass,
            InstrumentKind::Harp => match instrument {
                Instrument::Harp(harp) if harp.kind == HarpKind::Folk => Figure::OpenFifths,
                _ => Figure::Broken,
            },
            _ => Figure::Broken,
        }
    }
}

/// `track` with a left hand made up under its melody, for a piano, a
/// harpsichord, an organ or a harp: to call before
/// [`crate::improvise_expression`] and [`crate::Session::plan`].
///
/// The key and the chords are guessed from the notes of the melody in each
/// of `bars`, the likeliest as in the songs the rules are fitted to; the
/// notes of `figure` are added after the events of the track, of
/// [`Hand::Lower`], without a weight, at 0 dB but for a hymn's, each below the melody that
/// sounds with it. They start with the bar the melody starts in (after an
/// upbeat of less than half a bar, with the next) and end with the
/// melody. A [`Style::Melody`] becomes a [`Style::Harmony`] led by its
/// highest notes; the events there stay as they are. The same track and
/// bars give the same left hand. A harp and a harpsichord roll their chords,
/// from the lowest note on.
///
/// One key is taken for the whole track. Where a song changes key, pass the
/// part in each key as a track of its own, with its bars.
///
/// A track comes back as it is on another instrument, in another style,
/// where a note is already of the lower hand, where the planner refuses its
/// times, and where the bars are not as [`Bars`] says or hold no note.
pub fn improvise_left_hand(track: Track, bars: &Bars, figure: Figure) -> Track {
    let Some(added) = left_hand(&track, bars, figure) else {
        return track;
    };
    let style = match track.style {
        Style::Melody => Style::Harmony(Lead::Highest),
        style => style,
    };
    let mut events = track.events;
    events.extend(added.into_iter().map(Event::Note));
    Track {
        style,
        events,
        ..track
    }
}

/// The notes of a chord above its root, in semitones: root, third, fifth and
/// what doubles the root, the seventh or the octave.
pub(crate) type Quality = [u8; 4];

const MAJOR_TRIAD: Quality = [0, 4, 7, 12];
const MINOR_TRIAD: Quality = [0, 3, 7, 12];
const DIMINISHED: Quality = [0, 3, 6, 12];
const SEVENTH: Quality = [0, 4, 7, 10];

/// The harmony of a mode, its tables in natural logarithms.
struct Mode {
    /// The roots above the tonic, in semitones, and the qualities.
    chords: &'static [(u8, Quality)],
    /// The share of each pitch class above the tonic in the time sung over
    /// each chord.
    melody: &'static [[f64; 12]],
    /// How often each chord is followed by each at the start of a bar, and
    /// in its middle.
    bars: &'static [&'static [f64]],
    halves: &'static [&'static [f64]],
    /// How often a melody starts and ends on each.
    first: &'static [f64],
    last: &'static [f64],
    /// How much rarer the mode is than major.
    share: f64,
}

/// The harmony of a major key.
const MAJOR: Mode = Mode {
    chords: &[
        (0, MAJOR_TRIAD),
        (2, MINOR_TRIAD),
        (4, MINOR_TRIAD),
        (5, MAJOR_TRIAD),
        (7, SEVENTH),
        (9, MINOR_TRIAD),
        (2, SEVENTH),
        (4, SEVENTH),
    ],
    melody: &[
        [
            -1.1, -6.7, -3.0, -6.7, -1.4, -3.3, -5.4, -1.4, -5.4, -3.3, -4.8, -3.9,
        ],
        [
            -3.3, -5.1, -1.4, -5.1, -2.5, -1.4, -5.9, -2.9, -5.0, -1.3, -5.8, -3.5,
        ],
        [
            -3.1, -5.6, -3.3, -5.7, -1.2, -4.2, -3.6, -1.0, -6.3, -3.4, -6.3, -1.7,
        ],
        [
            -1.6, -7.6, -2.9, -4.7, -3.2, -1.4, -6.2, -2.7, -4.8, -1.2, -4.8, -3.1,
        ],
        [
            -3.0, -5.8, -1.4, -5.2, -2.7, -2.2, -4.8, -1.2, -5.4, -2.8, -7.0, -2.0,
        ],
        [
            -1.1, -7.3, -3.0, -5.6, -1.3, -3.4, -4.3, -3.3, -4.9, -1.6, -7.9, -3.0,
        ],
        [
            -1.7, -6.1, -1.2, -5.4, -2.7, -5.8, -2.2, -3.2, -5.4, -1.6, -7.7, -2.5,
        ],
        [
            -3.1, -4.5, -2.7, -5.8, -0.9, -3.4, -4.1, -5.0, -2.0, -3.3, -6.5, -1.4,
        ],
    ],
    bars: &[
        &[-0.8, -3.4, -4.2, -2.1, -1.3, -3.2, -3.5, -4.6],
        &[-1.5, -1.5, -3.9, -3.2, -1.1, -2.9, -3.3, -2.7],
        &[-1.1, -2.6, -2.1, -2.6, -1.9, -2.2, -2.3, -4.0],
        &[-0.9, -2.4, -3.7, -1.9, -1.6, -3.5, -2.9, -3.6],
        &[-0.5, -4.0, -3.9, -3.6, -1.3, -3.3, -3.3, -4.4],
        &[-2.0, -2.3, -2.7, -2.2, -1.9, -1.6, -2.2, -2.2],
        &[-1.9, -4.1, -3.8, -4.2, -0.4, -5.1, -2.0, -4.9],
        &[-2.7, -2.9, -3.6, -2.7, -2.6, -0.8, -4.6, -1.4],
    ],
    halves: &[
        &[-0.5, -4.0, -3.9, -2.8, -1.4, -3.8, -3.9, -4.6],
        &[-2.3, -1.0, -4.1, -2.5, -1.2, -3.1, -3.0, -3.5],
        &[-1.3, -2.5, -1.2, -3.4, -1.5, -4.7, -2.9, -3.9],
        &[-1.3, -2.8, -4.4, -0.9, -1.7, -3.7, -3.3, -4.8],
        &[-1.3, -4.6, -3.8, -4.4, -0.5, -4.2, -2.8, -4.8],
        &[-2.0, -2.6, -3.1, -2.5, -2.4, -1.0, -2.5, -2.0],
        &[-3.5, -4.0, -3.7, -3.3, -1.1, -3.2, -0.7, -6.5],
        &[-3.1, -3.8, -3.6, -3.4, -3.2, -1.5, -4.7, -0.5],
    ],
    first: &[-0.3, -3.9, -4.2, -4.1, -1.9, -3.2, -5.0, -5.5],
    last: &[-0.1, -5.0, -5.0, -3.9, -3.2, -3.4, -5.0, -6.6],
    share: 0.0,
};

/// The harmony of a minor key.
const MINOR: Mode = Mode {
    chords: &[
        (0, MINOR_TRIAD),
        (3, MAJOR_TRIAD),
        (5, MINOR_TRIAD),
        (7, SEVENTH),
        (8, MAJOR_TRIAD),
        (10, SEVENTH),
        (2, DIMINISHED),
    ],
    melody: &[
        [
            -1.1, -6.6, -2.9, -1.7, -3.3, -3.5, -5.6, -1.2, -3.7, -5.1, -4.5, -4.5,
        ],
        [
            -3.1, -3.3, -3.8, -1.3, -6.4, -3.0, -7.8, -1.2, -3.5, -4.5, -1.6, -5.0,
        ],
        [
            -1.3, -4.5, -2.7, -3.2, -4.7, -1.5, -7.0, -2.7, -1.4, -10.3, -3.2, -4.4,
        ],
        [
            -3.6, -6.8, -1.4, -3.0, -4.3, -2.4, -5.9, -0.9, -3.4, -4.3, -6.2, -2.1,
        ],
        [
            -1.2, -4.8, -3.2, -1.5, -5.0, -3.1, -3.1, -3.0, -1.4, -5.5, -3.3, -5.3,
        ],
        [
            -2.8, -6.7, -1.8, -2.9, -6.0, -1.3, -5.2, -2.8, -2.2, -5.2, -1.3, -4.9,
        ],
        [
            -2.4, -4.7, -1.3, -2.8, -5.4, -1.5, -8.7, -2.7, -1.5, -8.7, -4.3, -3.1,
        ],
    ],
    bars: &[
        &[-0.6, -3.2, -2.1, -1.6, -2.8, -3.4, -3.9],
        &[-1.8, -1.2, -2.9, -2.4, -1.6, -1.8, -4.8],
        &[-0.8, -3.0, -2.1, -1.4, -3.1, -2.9, -3.4],
        &[-0.4, -3.7, -3.3, -1.8, -3.0, -4.3, -4.4],
        &[-1.4, -2.0, -2.0, -2.1, -1.3, -2.9, -3.3],
        &[-2.4, -0.6, -2.9, -2.7, -3.2, -1.7, -5.3],
        &[-0.9, -2.9, -3.3, -1.0, -2.9, -2.9, -3.3],
    ],
    halves: &[
        &[-0.5, -3.4, -2.8, -1.5, -3.5, -4.1, -6.5],
        &[-2.1, -0.6, -3.3, -2.9, -3.2, -1.7, -4.5],
        &[-1.6, -2.8, -1.0, -1.8, -3.2, -2.4, -2.4],
        &[-1.5, -4.0, -3.1, -0.4, -3.7, -4.6, -4.2],
        &[-2.0, -2.4, -2.7, -2.7, -0.6, -2.9, -3.6],
        &[-2.4, -1.3, -3.4, -2.6, -4.0, -0.7, -3.6],
        &[-3.2, -2.2, -1.6, -1.0, -2.8, -2.8, -1.9],
    ],
    first: &[-0.3, -3.1, -3.3, -1.8, -3.7, -5.7, -5.7],
    last: &[-0.2, -3.3, -3.1, -2.8, -3.5, -5.7, -4.6],
    share: -3.1,
};

/// How much the notes of a span filled by the melody count against one step
/// from chord to chord: to choose the chords, and to guess the key. Best for
/// the songs the tables are from.
const MELODY_FOR_CHORDS: f64 = 4.0;
const MELODY_FOR_KEY: f64 = 2.0;

/// The share of a pitch class as often as any other: 1 in 12.
const EVEN: f64 = -2.484_906_649_788;

/// The lowest key of the roots, which reach up to an octave above: about the
/// middle half of the lowest notes in the songs' left hands, higher for
/// chords struck in close position.
const LOWEST_ROOT: u8 = 38;
const LOWEST_CLOSE_ROOT: u8 = 43;

/// The lowest string of the folk harp, C2, under which its figure does not go.
const LOWEST_OPEN: u8 = 36;

/// The least semitones between the left hand and the melody over it.
pub(crate) const UNDER_MELODY: u8 = 3;

/// The time from one note of a chord to the next above, as a harpist and a
/// harpsichordist roll it. Guesses; within what the planner takes for one
/// chord.
const HARP_ROLL: Micros = Micros(28_000);
const HARPSICHORD_ROLL: Micros = Micros(18_000);

/// The level of each voice of a hymn, in dB under the melody: together they
/// are about 3 dB softer than it, as on an organ's second manual. A guess.
const VOICE_DB: f64 = -8.0;

/// A bar, or half of one, with one chord.
struct Span {
    start: Micros,
    end: Micros,
    /// Whether it starts a bar.
    first: bool,
    /// The beats it lasts.
    beats: u32,
    /// The time each pitch class sounds in the melody, as a share of the
    /// span.
    sung: [f64; 12],
    /// The lowest key of the melody in it.
    lowest: Option<u8>,
}

fn left_hand(track: &Track, bars: &Bars, figure: Figure) -> Option<Vec<TrackNote>> {
    let played = matches!(
        track.instrument.kind(),
        InstrumentKind::Piano
            | InstrumentKind::Harpsichord
            | InstrumentKind::Organ
            | InstrumentKind::Harp
    );
    if !played || !matches!(track.style, Style::Melody | Style::Harmony(_)) || !bars.are_valid() {
        return None;
    }
    let mut melody = Vec::new();
    for event in &track.events {
        melody.extend(strikes_of(event)?);
    }
    let spans = spans(&melody, bars)?;
    let (tonality, chords) = chords(&spans);
    let touch = Touch::of(track);
    let mut notes = Vec::new();
    if figure == Figure::MovingBass {
        let played = &spans[..spans.len() - 1];
        move_bass(played, &chords, tonality, bars, &mut notes);
    }
    if figure == Figure::OpenFifths {
        play_open(&spans, &chords, bars.division, touch, &mut notes);
        return Some(notes);
    }
    let voices = match figure {
        Figure::Hymn => lead(&chords, &lowest_melody(&spans)),
        _ => vec![None; spans.len()],
    };
    let last = spans.len() - 1;
    for (i, (span, &(root, quality))) in spans.iter().zip(&chords).enumerate() {
        if let Some(voices) = voices[i] {
            sing(span, voices, touch, &mut notes);
            continue;
        }
        // The last chord is struck and held.
        let figure = match figure {
            _ if i == last => Figure::Held,
            Figure::MovingBass => continue,
            figure => figure,
        };
        play(
            span,
            root,
            quality,
            bars.division,
            figure,
            touch,
            &mut notes,
        );
    }
    Some(notes)
}

/// How an instrument is played by the left hand.
#[derive(Clone, Copy)]
struct Touch {
    /// The time from one note of a chord to the next above.
    roll: Micros,
    /// Whether a note sounds as loud until its end: then a broken chord does
    /// not ring on, and a voice that stays holds its key.
    sustains: bool,
}

impl Touch {
    fn of(track: &Track) -> Touch {
        let kind = track.instrument.kind();
        let roll = match kind {
            InstrumentKind::Harp => HARP_ROLL,
            InstrumentKind::Harpsichord => HARPSICHORD_ROLL,
            _ => Micros(0),
        };
        Touch {
            roll,
            sustains: kind == InstrumentKind::Organ,
        }
    }

    /// Strikes the keys of a chord, the lowest at `from`, until `to`.
    fn strike(self, from: Micros, to: Micros, keys: &[u8], notes: &mut Vec<TrackNote>) {
        if from >= to {
            return;
        }
        let lasts = to.0 - from.0;
        // A short chord is rolled faster.
        let gap = self.roll.0.min(lasts / 8);
        for (&key, place) in keys.iter().zip(0..) {
            let later = gap * place;
            let start = Micros(from.0 + later);
            let note = TrackNote::new(Pitch::Key(key), start, Micros(lasts - later));
            notes.push(note.hand(Hand::Lower));
        }
    }
}

/// The lowest key of the melody over each of `spans`; where it rests, as
/// before.
fn lowest_melody(spans: &[Span]) -> Vec<u8> {
    let first = spans.iter().find_map(|span| span.lowest);
    let mut key = first.unwrap_or_default();
    let mut lowest = Vec::with_capacity(spans.len());
    for span in spans {
        key = span.lowest.unwrap_or(key);
        lowest.push(key);
    }
    lowest
}

/// Plays `chords` over `spans` in open fifths, both halves of a bar as one
/// where the chord stays.
fn play_open(
    spans: &[Span],
    chords: &[(u8, Quality)],
    division: u8,
    touch: Touch,
    notes: &mut Vec<TrackNote>,
) {
    let mut i = 0;
    while i < spans.len() {
        let (span, chord) = (&spans[i], chords[i]);
        let whole = spans
            .get(i + 1)
            .filter(|next| !next.first && chords[i + 1] == chord);
        let (end, beats, lowest) = match whole {
            Some(next) => (
                next.end,
                span.beats + next.beats,
                [span.lowest, next.lowest].into_iter().flatten().min(),
            ),
            None => (span.end, span.beats, span.lowest),
        };
        i += if whole.is_some() { 2 } else { 1 };
        let (root, [_, third, fifth, _]) = chord;
        // A diminished chord has no fifth to leave open.
        let fifth = if fifth == 7 { fifth } else { third };
        let ceiling = lowest.map_or(127, |key| key.saturating_sub(UNDER_MELODY));
        let mut bass = LOWEST_ROOT + (root + 12 - LOWEST_ROOT % 12) % 12;
        if bass + fifth > ceiling && bass >= LOWEST_OPEN + 12 {
            bass -= 12;
        }
        let open = [bass, bass + fifth, bass + 12];
        if i == spans.len() {
            let keys: Vec<u8> = open.into_iter().filter(|&key| key <= ceiling).collect();
            touch.strike(span.start, end, &keys, notes);
            return;
        }
        let struck = open_steps(beats, u32::from(division));
        let parts = beats * u32::from(division);
        let lasts = i128::from(end.0 - span.start.0);
        let at = |part: u32| {
            Micros(span.start.0 + (lasts * i128::from(part) / i128::from(parts)) as i64)
        };
        for (j, &(part, step)) in struck.iter().enumerate() {
            let key = open[step];
            if key > ceiling {
                continue;
            }
            // Until its string is plucked again, or the chord changes.
            let mut later = struck[j + 1..].iter();
            let again =
                later.find(|next| next.1 == step || touch.sustains && open[next.1] <= ceiling);
            let to = again.map_or(end, |next| at(next.0));
            touch.strike(at(part), to, &[key], notes);
        }
    }
}

/// Where in a chord of `beats` beats of `division` parts open fifths strike,
/// in parts, and which of root, fifth and octave.
fn open_steps(beats: u32, division: u32) -> Vec<(u32, usize)> {
    let parts = beats * division;
    // The parts between the notes of the rise: a beat in a waltz, else an
    // eighth.
    let apart = match (beats, division) {
        (3, 1 | 2 | 4) => division,
        (_, 4) => 2,
        _ => 1,
    };
    let mut steps: Vec<(u32, usize)> = match parts.div_ceil(apart) {
        1 => vec![(0, 0)],
        2 => vec![(0, 0), (apart, 2)],
        _ => vec![(0, 0), (apart, 1), (2 * apart, 2)],
    };
    let risen = steps.last().map_or(0, |step| step.0);
    let beats_after = (1..beats)
        .map(|beat| beat * division)
        .filter(|&at| at > risen);
    steps.extend(beats_after.zip([1, 2].into_iter().cycle()));
    steps
}

/// Moves a bass line through `chords` over `spans`, each note until the next.
/// Where the melody leaves it no room anywhere, it rests.
fn move_bass(
    spans: &[Span],
    chords: &[(u8, Quality)],
    tonality: Tonality,
    bars: &Bars,
    notes: &mut Vec<TrackNote>,
) {
    let mut places = Vec::new();
    let mut times = Vec::new();
    let lowest = lowest_melody(spans);
    for (i, (span, &chord)) in spans.iter().zip(chords).enumerate() {
        let closes_bar = spans.get(i + 1).is_none_or(|next| next.first);
        let lasts = span.end.0 - span.start.0;
        let parts = span.beats * u32::from(bars.division);
        for part in 0..parts {
            let on_beat = part.is_multiple_of(u32::from(bars.division));
            let last_beat = part + u32::from(bars.division) >= parts;
            if !on_beat && bars.division != 3 && !(closes_bar && last_beat) {
                continue;
            }
            let at = i128::from(lasts) * i128::from(part) / i128::from(parts);
            times.push(Micros(span.start.0 + at as i64));
            places.push(Place {
                chord,
                first: part == 0,
                ceiling: lowest[i].saturating_sub(UNDER_MELODY),
            });
        }
    }
    let Some(keys) = line(&places, tonality) else {
        return;
    };
    let ends = times.iter().skip(1).copied();
    let ends = ends.chain(spans.last().map(|span| span.end));
    for ((&start, end), key) in times.iter().zip(ends).zip(keys) {
        if start < end {
            let length = Micros(end.0 - start.0);
            notes.push(TrackNote::new(Pitch::Key(key), start, length).hand(Hand::Lower));
        }
    }
}

/// Plays `voices` over `span`. On an instrument that sustains, a tenor or an
/// alto that stays holds its key on from the chord before, for as long as a
/// note may last.
fn sing(span: &Span, voices: Voices, touch: Touch, notes: &mut Vec<TrackNote>) {
    let [bass, upper @ ..] = voices;
    let mut struck = vec![bass];
    for key in upper {
        // Held since several chords ago, it lies far back.
        let held = notes
            .iter_mut()
            .rev()
            .take_while(|note| span.end.0 - note.start.0 <= MAX_NOTE.0)
            .find(|note| {
                note.pitch == Pitch::Key(key) && note.start.0 + note.length.0 == span.start.0
            });
        match held {
            Some(note) if touch.sustains => note.length = Micros(span.end.0 - note.start.0),
            _ => struck.push(key),
        }
    }
    let first = notes.len();
    touch.strike(span.start, span.end, &struck, notes);
    // The planner lifts the highest note of a chord over the others, here
    // the voices are to sound alike.
    let under = 20.0 * level_under_lead(struck.len()).log10();
    for (note, place) in notes[first..].iter_mut().zip(1..) {
        let planned = if place == struck.len() { 0.0 } else { under };
        note.gain_db = VOICE_DB - planned;
    }
}

/// The spans of `bars` from the first note of `melody` to its end; none
/// without a note.
fn spans(melody: &[Strike], bars: &Bars) -> Option<Vec<Span>> {
    let first = melody.iter().map(|n| n.start).min()?;
    let last = melody.iter().map(|n| n.end).max()?;
    let mut spans = Vec::new();
    for bar in bars.starts.windows(2) {
        let (start, end) = (bar[0], bar[1]);
        let middle = Micros(start.0 + (end.0 - start.0) / 2);
        // An upbeat has no chord of its own.
        if first >= middle || start >= last {
            continue;
        }
        let beats = u32::from(bars.beats);
        if bars.halved() {
            spans.push((start, middle, true, beats / 2));
            if middle < last {
                spans.push((middle, end, false, beats / 2));
            }
        } else {
            spans.push((start, end, true, beats));
        }
    }
    // The last chord ends with the melody.
    if let Some((_, end, ..)) = spans.last_mut() {
        *end = last.min(*end);
    }
    let spans: Vec<Span> = spans
        .into_iter()
        .map(|(start, end, first, beats)| {
            let mut sung = [0.0; 12];
            let mut lowest: Option<u8> = None;
            for &Strike {
                start: from,
                end: to,
                key,
            } in melody
            {
                let both = to.min(end).0.saturating_sub(from.max(start).0);
                if both > 0 {
                    sung[usize::from(key % 12)] += both as f64 / (end.0 - start.0) as f64;
                    lowest = Some(lowest.map_or(key, |low| low.min(key)));
                }
            }
            Span {
                start,
                end,
                first,
                beats,
                sung,
                lowest,
            }
        })
        .collect();
    (!spans.is_empty()).then_some(spans)
}

/// The likeliest key, and in it the likeliest chord of each of `spans`, its
/// root's pitch class and its quality.
fn chords(spans: &[Span]) -> (Tonality, Vec<(u8, Quality)>) {
    let mut best = (f64::NEG_INFINITY, (&MAJOR, false), 0);
    for mode in [(&MAJOR, false), (&MINOR, true)] {
        for tonic in 0..12 {
            let (score, _) = likeliest(spans, mode.0, tonic, MELODY_FOR_KEY);
            if score + mode.0.share > best.0 {
                best = (score + mode.0.share, mode, tonic);
            }
        }
    }
    let (_, (mode, minor), tonic) = best;
    let (_, path) = likeliest(spans, mode, tonic, MELODY_FOR_CHORDS);
    let chord = |i: usize| {
        let (root, quality) = mode.chords[i];
        ((root + tonic) % 12, quality)
    };
    ((tonic, minor), path.into_iter().map(chord).collect())
}

/// The likeliest chords of `mode` on `tonic` under the melody of `spans`,
/// which counts `weight` times, and how likely they are (Viterbi).
fn likeliest(spans: &[Span], mode: &Mode, tonic: u8, weight: f64) -> (f64, Vec<usize>) {
    let count = mode.chords.len();
    let fits = |span: &Span, chord: usize| {
        let shares = &mode.melody[chord];
        let fit = |class: usize| shares[(class + 12 - usize::from(tonic)) % 12] - EVEN;
        weight
            * (0..12)
                .map(|class| span.sung[class] * fit(class))
                .sum::<f64>()
    };
    let mut scores: Vec<f64> = (0..count)
        .map(|chord| mode.first[chord] + fits(&spans[0], chord))
        .collect();
    let mut before: Vec<Vec<usize>> = Vec::with_capacity(spans.len());
    for span in &spans[1..] {
        let steps = if span.first { mode.bars } else { mode.halves };
        let (from, next) = (0..count)
            .map(|to| {
                let (score, chord) =
                    best_of(scores.iter().zip(steps).map(|(s, step)| s + step[to]));
                (chord, score + fits(span, to))
            })
            .unzip();
        before.push(from);
        scores = next;
    }
    let (score, mut chord) = best_of((0..count).map(|i| scores[i] + mode.last[i]));
    let mut path = vec![chord];
    for from in before.iter().rev() {
        chord = from[chord];
        path.push(chord);
    }
    path.reverse();
    (score, path)
}

/// The highest of `scores` and where it is, the first of equals.
fn best_of(scores: impl Iterator<Item = f64>) -> (f64, usize) {
    scores
        .enumerate()
        .fold((f64::NEG_INFINITY, 0), |best, (i, score)| {
            if score > best.0 { (score, i) } else { best }
        })
}

/// Adds the notes of the chord on `root` in `span` to `notes`, as `figure`
/// plays them, each beat of `division` parts.
fn play(
    span: &Span,
    root: u8,
    quality: Quality,
    division: u8,
    figure: Figure,
    touch: Touch,
    notes: &mut Vec<TrackNote>,
) {
    let lowest = match figure {
        Figure::Held | Figure::Hymn | Figure::MovingBass | Figure::OpenFifths => LOWEST_CLOSE_ROOT,
        _ => LOWEST_ROOT,
    };
    let mut bass = lowest + (root + 12 - lowest % 12) % 12;
    // The highest key it may play; under a low melody it goes down an
    // octave.
    let ceiling = span
        .lowest
        .map_or(127, |key| key.saturating_sub(UNDER_MELODY));
    if bass + quality[2] > ceiling {
        bass -= 12;
    }
    let [_, third, fifth, top] = quality;
    let mut strike = |from: Micros, to: Micros, above: &[u8]| {
        let keys = above.iter().map(|above| bass + above);
        let keys: Vec<u8> = keys.filter(|&key| key <= ceiling).collect();
        touch.strike(from, to, &keys, notes);
    };
    let lasts = span.end.0 - span.start.0;
    let at = |part: u32, of: u32| {
        let share = i128::from(lasts) * i128::from(part) / i128::from(of);
        Micros(span.start.0 + share as i64)
    };
    match figure {
        Figure::Held | Figure::Hymn | Figure::MovingBass | Figure::OpenFifths => {
            strike(span.start, span.end, &[0, third, fifth]);
        }
        Figure::BassAndChords => {
            // A single beat has its bass on its first part.
            let parts = if span.beats > 1 {
                span.beats
            } else {
                u32::from(division)
            };
            let rings = if touch.sustains { 1 } else { parts };
            strike(span.start, at(rings, parts), &[0]);
            for part in 1..parts {
                let chord = [fifth, top, 12 + third];
                strike(at(part, parts), at(part + 1, parts), &chord);
            }
        }
        Figure::Broken => {
            let parts = span.beats * u32::from(division);
            // Up over an octave to the third, and back.
            let rise: &[u8] = match parts {
                0..=2 => &[0, 12 + third],
                3 => &[0, fifth, 12 + third],
                _ => &[0, fifth, top, 12 + third],
            };
            let above = |part: u32| {
                let around = 2 * (rise.len() - 1);
                let step = part as usize % around;
                rise[step.min(around - step)]
            };
            for part in 0..parts {
                // Until its key is struck again, or the chord changes.
                let again = |&next: &u32| touch.sustains || above(next) == above(part);
                let end = (part + 1..parts).find(again).unwrap_or(parts);
                strike(at(part, parts), at(end, parts), &[above(part)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Flute, Harp, Harpsichord, Instrument, Organ, Piano, Session, TrackChord};

    /// Notes of `keys` (0: a rest) and lengths in beats of 500 ms.
    fn melody(notes: &[(u8, i64)]) -> Track {
        let mut at = 0;
        let mut events = Vec::new();
        for &(key, beats) in notes {
            if key > 0 {
                let (start, length) = (Micros(at * 500_000), Micros(beats * 500_000));
                events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
            }
            at += beats;
        }
        let piano = Instrument::Piano(Piano::default());
        Track::new(piano, Style::Melody, events)
    }

    /// `count` bars of `beats` beats of 500 ms.
    fn bars(count: i64, beats: u8) -> Bars {
        let length = 500_000 * i64::from(beats);
        Bars::new((0..=count).map(|i| Micros(i * length)).collect(), beats)
    }

    /// The keys, starts and lengths, in ms, of the lower hand.
    fn lower(track: &Track) -> Vec<(u8, i64, i64)> {
        let notes = track.events.iter().filter_map(|event| match event {
            Event::Note(note) if note.hand == Hand::Lower => {
                let Pitch::Key(key) = note.pitch else {
                    panic!("{note:?}");
                };
                Some((key, note.start.0 / 1000, note.length.0 / 1000))
            }
            _ => None,
        });
        notes.collect()
    }

    /// The first two lines of Twinkle, Twinkle, Little Star, in C.
    fn twinkle() -> Track {
        melody(&[
            (72, 1),
            (72, 1),
            (79, 1),
            (79, 1),
            (81, 1),
            (81, 1),
            (79, 2),
            (77, 1),
            (77, 1),
            (76, 1),
            (76, 1),
            (74, 1),
            (74, 1),
            (72, 2),
        ])
    }

    fn roots(track: &Track, count: i64, beats: u8) -> Vec<(u8, u8)> {
        let bars = bars(count, beats);
        let heard = track.events.iter().flat_map(|e| strikes_of(e).unwrap());
        let spans = spans(&heard.collect::<Vec<_>>(), &bars).unwrap();
        let chords = chords(&spans).1.into_iter();
        chords.map(|(root, quality)| (root, quality[1])).collect()
    }

    /// The chords one expects, in any key.
    #[test]
    fn finds_the_chords_of_a_song() {
        let song = twinkle();
        // C C, F C, F C, G C.
        let expected = [0, 0, 5, 0, 5, 0, 7, 0].map(|root| (root, 4));
        assert_eq!(roots(&song, 4, 4), expected);
        let mut higher = song;
        for event in &mut higher.events {
            if let Event::Note(TrackNote {
                pitch: Pitch::Key(key),
                ..
            }) = event
            {
                *key += 4;
            }
        }
        assert_eq!(
            roots(&higher, 4, 4),
            expected.map(|(root, third)| ((root + 4) % 12, third))
        );
        // In A minor: Am, Dm, E, Am.
        let minor = melody(&[
            (69, 2),
            (72, 1),
            (74, 2),
            (77, 1),
            (76, 1),
            (74, 1),
            (71, 1),
            (69, 3),
        ]);
        assert_eq!(roots(&minor, 4, 3), [(9, 3), (2, 3), (4, 4), (9, 3)]);
    }

    #[test]
    fn plays_its_figures() {
        let with = |figure| improvise_left_hand(twinkle(), &bars(4, 4), figure);
        let broken = with(Figure::Broken);
        // C3, G3, C4 and E4, each ringing on to the next chord; the last
        // chord struck.
        let first = [
            (48, 0, 1000),
            (55, 250, 750),
            (60, 500, 500),
            (64, 750, 250),
        ];
        assert_eq!(lower(&broken)[..4], first);
        let last = [(48, 7000, 1000), (52, 7000, 1000), (55, 7000, 1000)];
        assert_eq!(lower(&broken)[28..], last);
        let chords = with(Figure::BassAndChords);
        let first = [
            (48, 0, 1000),
            (55, 500, 500),
            (60, 500, 500),
            (64, 500, 500),
        ];
        assert_eq!(lower(&chords)[..4], first);
        let held = with(Figure::Held);
        assert_eq!(
            lower(&held)[..3],
            [(48, 0, 1000), (52, 0, 1000), (55, 0, 1000)]
        );
        assert_eq!(with(Figure::Broken), broken);
        // The melody stays, now led in a harmony.
        assert_eq!(broken.style, Style::Harmony(Lead::Highest));
        assert_eq!(broken.events[..14], twinkle().events);
        let plan = Session::new(48_000).unwrap().plan(&broken).unwrap();
        assert_eq!(plan.held(), 48_000 * 8);
    }

    /// An organ's hymn: the bass anew with each chord, a tenor and an alto
    /// that stay held on, all until the melody ends.
    #[test]
    fn plays_a_hymn() {
        let organ = Instrument::Organ(Organ::default());
        assert_eq!(Figure::usual(&organ), Figure::Hymn);
        let song = Track {
            instrument: organ,
            ..twinkle()
        };
        let bars = bars(4, 4);
        let played = improvise_left_hand(song.clone(), &bars, Figure::Hymn);
        let voices = lower(&played);
        let sounding = |at: i64| {
            let on = voices.iter().filter(|n| n.1 <= at && at < n.1 + n.2);
            let mut keys: Vec<u8> = on.map(|n| n.0).collect();
            keys.sort_unstable();
            keys
        };
        let mut struck = 0;
        for half in 0..8 {
            let keys = sounding(1000 * half);
            assert_eq!(keys.len(), 3, "{keys:?}");
            assert_eq!(sounding(1000 * half + 999), keys);
            struck += voices.iter().filter(|n| n.1 == 1000 * half).count();
        }
        assert_eq!(voices.len(), struck);
        assert!(struck < 8 * 3, "{voices:?}");
        for at in [0, 7000] {
            assert_eq!(sounding(at)[0] % 12, 0, "{voices:?}");
        }
        // The planner gives all voices one level.
        let harp = Track {
            instrument: Instrument::Harp(Harp::default()),
            ..played.clone()
        };
        let plan = Session::new(48_000).unwrap().plan(&harp).unwrap();
        let level = |p: &crate::Placement| p.gain * p.level;
        let held = plan.placements().iter().filter(|p| !p.release);
        let quiet = held.map(level).filter(|l| *l < 0.5);
        let quiet: Vec<f64> = quiet.collect();
        assert_eq!(quiet.len(), voices.len());
        let expected = 10f64.powf(VOICE_DB / 20.0);
        assert!(
            quiet.iter().all(|l| (l - expected).abs() < 1e-3),
            "{quiet:?}"
        );
        // A piano's notes fade: it strikes all of them.
        let piano = improvise_left_hand(twinkle(), &bars, Figure::Hymn);
        assert_eq!(lower(&piano).len(), 8 * 3);
        // Broken on the organ, one note at a time.
        let broken = lower(&improvise_left_hand(song, &bars, Figure::Broken));
        assert!(broken[..28].iter().all(|n| n.2 == 250), "{broken:?}");
    }

    /// A voice that stays over many chords is one note, but never one
    /// longer than a note may last.
    #[test]
    fn holds_a_voice_of_a_hymn_that_stays() {
        let bars = |last: i64, micros: i64| {
            let starts = (0..=last).map(|bar| Micros(bar * micros)).collect();
            Bars::new(starts, 4)
        };
        for (micros, longest) in [(2_000_000, 16_000_000), (20_000_000, 60_000_000)] {
            let melody = [72, 72, 72, 72, 72, 72, 72, 72].iter().zip(0..);
            let melody = melody.map(|(&key, bar)| {
                Event::Note(TrackNote::new(
                    Pitch::Key(key),
                    Micros(bar * micros),
                    Micros(micros),
                ))
            });
            let organ = Instrument::Organ(Organ::default());
            let song = Track::new(organ, Style::Melody, melody.collect());
            let voices = lower(&improvise_left_hand(song, &bars(8, micros), Figure::Hymn));
            for (i, &(key, start, length)) in voices.iter().enumerate() {
                assert!(1000 * length <= longest, "{voices:?}");
                let again = |&&(k, s, l): &&(u8, i64, i64)| {
                    k == key && s == start + length && 1000 * (length + l) <= longest
                };
                // The bass is struck anew with each chord.
                let lowest = voices.iter().all(|v| v.1 != start || v.0 >= key);
                assert!(
                    lowest || voices[i..].iter().find(again).is_none(),
                    "{voices:?}"
                );
            }
        }
    }

    #[test]
    fn moves_the_bass_of_a_harpsichord() {
        let harpsichord = Instrument::Harpsichord(Harpsichord::default());
        assert_eq!(Figure::usual(&harpsichord), Figure::MovingBass);
        let song = Track {
            instrument: harpsichord,
            ..twinkle()
        };
        let played = lower(&improvise_left_hand(song, &bars(4, 4), Figure::MovingBass));
        // A note a beat, five in a bar, then the last chord, rolled.
        let (line, chord) = played.split_at(played.len() - 3);
        let in_bar: Vec<i64> = line[..5].iter().map(|n| n.1).collect();
        assert_eq!(in_bar, [0, 500, 1000, 1500, 1750]);
        assert_eq!(line.len(), 3 * 5 + 3);
        assert!(line.windows(2).all(|n| n[0].1 + n[0].2 == n[1].1));
        assert_eq!(line[0].0 % 12, 0);
        assert_eq!([chord[0].1, chord[1].1, chord[2].1], [7000, 7018, 7036]);
        // Three to a beat in 6/8.
        let jig = melody(&[(76, 3), (79, 3), (72, 6)]);
        let six = Bars::new(vec![Micros(0), Micros(3_000_000), Micros(6_000_000)], 2).division(3);
        let played = lower(&improvise_left_hand(jig, &six, Figure::MovingBass));
        assert_eq!(played[3].1, 1500);
    }

    #[test]
    fn rolls_the_chords_of_a_harp() {
        let harp = Instrument::Harp(Harp::default());
        assert_eq!(Figure::usual(&harp), Figure::Broken);
        let song = Track {
            instrument: harp,
            ..twinkle()
        };
        let played = improvise_left_hand(song, &bars(4, 4), Figure::Held);
        let first = [(48, 0, 1000), (52, 28, 972), (55, 56, 944)];
        assert_eq!(lower(&played)[..3], first);
    }

    /// Root, fifth and octave, over a whole bar where the chord stays, and
    /// no third anywhere.
    #[test]
    fn plays_open_fifths_on_a_folk_harp() {
        let harp = Instrument::Harp(Harp::default().kind(HarpKind::Folk));
        assert_eq!(Figure::usual(&harp), Figure::OpenFifths);
        let on = |song: Track, bars: &Bars| {
            let song = Track {
                instrument: harp.clone(),
                ..song
            };
            lower(&improvise_left_hand(song, bars, Figure::OpenFifths))
        };
        let played = on(twinkle(), &bars(4, 4));
        // C for the first bar, then F and C, half a bar each.
        let first = [
            (48, 0, 2000),
            (55, 250, 750),
            (60, 500, 1000),
            (55, 1000, 1000),
            (60, 1500, 500),
            (41, 2000, 1000),
            (48, 2250, 750),
            (53, 2500, 500),
            (48, 3000, 1000),
        ];
        assert_eq!(played[..9], first);
        let last = [(48, 7000, 1000), (55, 7028, 972), (60, 7056, 944)];
        assert_eq!(played[played.len() - 3..], last);
        // Only notes of C, F and G without their thirds.
        assert!(played.iter().all(|n| [0, 5, 7, 2].contains(&(n.0 % 12))));
        let waltz = on(melody(&[(76, 3), (79, 3), (72, 3)]), &bars(3, 3));
        assert_eq!(
            waltz[..3],
            [(48, 0, 1500), (55, 500, 1000), (60, 1000, 500)]
        );
        // Three eighths in half a bar of 6/8.
        let of = |beats, division| open_steps(beats, division);
        assert_eq!(of(1, 3), [(0, 0), (1, 1), (2, 2)]);
        assert_eq!(of(2, 3), [(0, 0), (1, 1), (2, 2), (3, 1)]);
        assert_eq!(of(2, 4), [(0, 0), (2, 1), (4, 2)]);
        assert_eq!(of(1, 1), [(0, 0)]);
        assert_eq!(of(1, 2), [(0, 0), (1, 2)]);
    }

    /// Up and back in three beats, three notes in half a bar of 6/8.
    #[test]
    fn fits_the_metre() {
        let waltz = melody(&[(76, 3), (79, 3), (72, 3)]);
        let played = improvise_left_hand(waltz, &bars(3, 3), Figure::Broken);
        let first: Vec<(u8, i64)> = lower(&played)[..6].iter().map(|n| (n.0, n.1)).collect();
        assert_eq!(
            first,
            [
                (48, 0),
                (55, 250),
                (60, 500),
                (64, 750),
                (60, 1000),
                (55, 1250)
            ]
        );
        let jig = melody(&[(76, 3), (79, 3), (72, 6)]);
        let six = Bars::new(vec![Micros(0), Micros(3_000_000), Micros(6_000_000)], 2).division(3);
        for figure in [Figure::Broken, Figure::BassAndChords] {
            let played = lower(&improvise_left_hand(jig.clone(), &six, figure));
            let first = played.iter().take_while(|n| n.1 < 1500);
            let mut starts: Vec<i64> = first.map(|n| n.1).collect();
            starts.dedup();
            assert_eq!(starts, [0, 500, 1000], "{figure:?}");
            assert!(played.iter().any(|n| n.0 == 64), "{figure:?}: {played:?}");
        }
    }

    /// An upbeat stands alone, and the left hand stays under the melody and
    /// ends with it.
    #[test]
    fn stays_under_the_melody() {
        let low = melody(&[(0, 3), (55, 1), (60, 4), (59, 2), (55, 2), (60, 3), (0, 1)]);
        for figure in [
            Figure::Broken,
            Figure::BassAndChords,
            Figure::Held,
            Figure::Hymn,
            Figure::MovingBass,
            Figure::OpenFifths,
        ] {
            let played = improvise_left_hand(low.clone(), &bars(6, 4), figure);
            let added = lower(&played);
            assert_eq!(added.iter().map(|n| n.1).min(), Some(2000));
            assert_eq!(added.iter().map(|n| n.1 + n.2).max(), Some(7500));
            for &(key, start, length) in &added {
                for event in &low.events {
                    let n = strikes_of(event).unwrap()[0];
                    let together = n.start.0 < (start + length) * 1000 && n.end.0 > start * 1000;
                    assert!(!together || key + UNDER_MELODY <= n.key, "{figure:?} {key}");
                }
            }
        }
    }

    #[test]
    fn leaves_what_it_cannot_play_under() {
        let song = twinkle();
        let good = bars(4, 4);
        let of = |instrument| Track {
            instrument,
            ..song.clone()
        };
        let mut two_hands = song.clone();
        let low = TrackNote::new(Pitch::Key(48), Micros(0), Micros(9));
        two_hands.events.push(Event::Note(low.hand(Hand::Lower)));
        let mut early = song.clone();
        let chord = TrackChord::new(vec![Pitch::Key(60)], Micros(-1), Micros(9));
        early.events.push(Event::Chord(chord));
        for track in [
            of(Instrument::Flute(Flute::default())),
            Track {
                style: Style::Single,
                ..song.clone()
            },
            two_hands,
            early,
            melody(&[]),
        ] {
            assert_eq!(
                improvise_left_hand(track.clone(), &good, Figure::Held),
                track
            );
        }
        let late = Micros(i64::MAX);
        for bars in [
            Bars::new(Vec::new(), 4),
            Bars::new(vec![Micros(0)], 4),
            Bars::new(vec![Micros(5), Micros(5)], 4),
            Bars::new(vec![Micros(-1), Micros(5)], 4),
            Bars::new(vec![Micros(i64::MAX - 1), late], 4),
            bars(4, 0),
            bars(4, 17),
            bars(4, 4).division(0),
        ] {
            assert_eq!(improvise_left_hand(song.clone(), &bars, Figure::Held), song);
        }
        let long = Bars::new(vec![Micros(0), late], 16).division(4);
        assert_ne!(
            improvise_left_hand(song.clone(), &long, Figure::Broken),
            song
        );
    }
}
