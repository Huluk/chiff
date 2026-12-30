//! A left hand made up under a melody: the figure that plays the chords given.
//!
//! The figures are common ones of the left hands in the songs of the OpenScore
//! Lieder Corpus (see `CREDITS.md`), but for that of a hymn, whose voices are
//! led in `voices.rs`, and the bass line that moves, of `bass.rs`.

use std::collections::BTreeMap;

use crate::arrange::bars::Bars;
use crate::arrange::bass::{Place, line};
use crate::arrange::error::HandError;
use crate::arrange::hands::{Span, Strike, under_melody, with_notes};
use crate::arrange::harmony::{Harmony, Key, Quality};
use crate::arrange::open_chords;
use crate::arrange::right_tables::levels;
use crate::arrange::style::Figure;
use crate::arrange::voices::{Voices, lead};
use crate::instrument::harp::roll::{self, Gaps};
use crate::plan::harmony::{CHORD_SPREAD, level_under_lead};
use crate::plan::rules::{chord_powers, roll_seed};
use crate::{Event, Hand, InstrumentKind, Lead, MAX_NOTE, Micros, Pitch, Style, Track, TrackNote};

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

/// `track` with the left hand of [`left_hand()`](crate::arrange::left_hand()).
pub(super) fn add(
    track: Track,
    bars: &Bars,
    figure: Figure,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    let added = made_up(&track, bars, figure, harmony)?;
    Ok(with_notes(track, added))
}

/// Whether an instrument has hands to write for.
pub(super) fn is_for(kind: InstrumentKind) -> bool {
    matches!(
        kind,
        InstrumentKind::Piano
            | InstrumentKind::Harpsichord
            | InstrumentKind::Organ
            | InstrumentKind::Harp
    )
}

fn made_up(
    track: &Track,
    bars: &Bars,
    figure: Figure,
    harmony: &Harmony,
) -> Result<Vec<TrackNote>, HandError> {
    if !is_for(track.instrument.kind()) {
        return Err(HandError::Instrument);
    }
    let (melody, (spans, chords)) = under_melody(track, bars, harmony)?;
    if spans.is_empty() {
        return Ok(Vec::new());
    }
    let touch = Touch::of(track);
    let mut notes = Vec::new();
    if matches!(
        figure,
        Figure::OpenChords | Figure::Rising | Figure::StrongAndWeak
    ) {
        let over = (&spans[..], &chords[..]);
        let sustains = touch.sustains;
        return Ok(open_chords::play(
            figure, track, bars, &melody, over, harmony, sustains,
        ));
    }
    if figure == Figure::MovingBass {
        let played = &spans[..spans.len() - 1];
        move_bass(played, &chords, harmony.key, bars, &mut notes);
    }
    if figure == Figure::OpenFifths {
        play_open(&spans, &chords, bars.division, touch, &mut notes);
        return Ok(notes);
    }
    let voices = match figure {
        Figure::Hymn => {
            let awaited: Vec<Option<u8>> = spans
                .iter()
                .zip(&chords)
                .map(|(span, &chord)| awaited(&melody, span.start, chord))
                .collect();
            lead(&chords, &lowest_melody(&spans), &awaited)
        }
        _ => vec![None; spans.len()],
    };
    let levels = levels(track);
    let last = spans.len() - 1;
    for (i, (span, &(root, quality))) in spans.iter().zip(&chords).enumerate() {
        if let Some(voices) = voices[i] {
            sing(span, voices, touch, levels, &mut notes);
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
    Ok(notes)
}

/// The levels of a hymn's voices, in dB against the melody.
#[derive(Clone, Copy)]
struct Levels {
    bass: f64,
    others: f64,
}

/// Those under `track`: as loud as the melody, the bass louder, where an organ's upper
/// voices are as loud, as [`RightFigure::MovingVoice`](crate::arrange::RightFigure)
/// makes them, so that all sing alike.
fn levels(track: &Track) -> Levels {
    let softer = Levels {
        bass: VOICE_DB,
        others: VOICE_DB,
    };
    if track.instrument.kind() != InstrumentKind::Organ
        || track.style != Style::Harmony(Lead::Highest)
    {
        return softer;
    }
    let mut chords: BTreeMap<Micros, Vec<(u8, f64)>> = BTreeMap::new();
    for event in &track.events {
        if let Event::Note(note) = event
            && let Pitch::Key(key) = note.pitch
        {
            let chord = chords.entry(note.start).or_default();
            chord.push((key, note.gain_db));
        }
    }
    let mut chords = chords.values().filter(|chord| chord.len() > 1);
    let is_equal = |chord: &Vec<(u8, f64)>| {
        let under = 20.0 * level_under_lead(chord.len()).log10();
        let top = chord.iter().max_by_key(|note| note.0);
        // The planner takes that much off the others.
        top.is_some_and(|top| {
            let mut others = chord.iter().filter(|note| note.0 < top.0);
            others.all(|note| note.1 + under > top.1 - 1.0)
        })
    };
    if chords.any(is_equal) {
        Levels {
            bass: levels::BASS_DB,
            others: levels::EQUAL_DB,
        }
    } else {
        softer
    }
}

/// The pitch class of `chord` that a voice under the melody comes to by a step down,
/// held over into the chord that starts `at`.
fn awaited(struck: &[Strike], at: Micros, chord: (u8, Quality)) -> Option<u8> {
    let is_in = |key: u8| chord.1.contains(&((key + 12 - chord.0) % 12));
    let sounding = |n: &&Strike| n.start <= at && n.end > at;
    let top = struck.iter().filter(sounding).map(|n| n.key).max()?;
    let held = |n: &&Strike| n.start < at && n.key < top && !is_in(n.key);
    struck
        .iter()
        .filter(sounding)
        .filter(held)
        .find_map(|held| {
            let to = |n: &&Strike| n.start == held.end && n.key < held.key && n.key + 2 >= held.key;
            let mut to = struck.iter().filter(to).map(|n| n.key);
            to.find(|&key| is_in(key)).map(|key| key % 12)
        })
}

/// How an instrument is played by the left hand.
#[derive(Clone, Copy)]
struct Touch<'a> {
    track: &'a Track,
    /// The time from one note of a chord to the next above.
    roll: Micros,
    /// Whether a note sounds as loud until its end: then a broken chord does
    /// not ring on, and a voice that stays holds its key.
    sustains: bool,
}

impl Touch<'_> {
    fn of(track: &Track) -> Touch<'_> {
        let kind = track.instrument.kind();
        let roll = match kind {
            InstrumentKind::Harp => HARP_ROLL,
            InstrumentKind::Harpsichord => HARPSICHORD_ROLL,
            _ => Micros(0),
        };
        Touch {
            track,
            roll,
            sustains: kind == InstrumentKind::Organ,
        }
    }

    /// How strong the notes of a chord of `count` come out.
    fn powers(self, count: usize) -> Vec<f64> {
        let leads = matches!(
            self.track.style,
            Style::Melody | Style::Harmony(Lead::Highest | Lead::Given(_))
        );
        chord_powers(leads, count)
    }

    /// Strikes the keys of a chord, the lowest at `from`, until `to`.
    fn strike(self, from: Micros, to: Micros, keys: &[u8], notes: &mut Vec<TrackNote>) {
        if from >= to {
            return;
        }
        let lasts = to.0 - from.0;
        // A short chord is rolled faster.
        let gap = self.roll.0.min(lasts / 8);
        let pitches: Vec<Pitch> = keys.iter().map(|&key| Pitch::Key(key)).collect();
        let seed = roll_seed(self.track, from, &pitches);
        let gaps = Gaps {
            quickest: gap / 2,
            slowest: gap,
            least: gap / 4,
            most: CHORD_SPREAD.0,
        };
        let later = roll::placed(keys.len(), gap, gaps, seed);
        let levels = roll::levels_db(&self.powers(keys.len()), seed);
        for ((pitch, later), db) in pitches.into_iter().zip(later).zip(levels) {
            let start = Micros(from.0 + later);
            let mut note = TrackNote::new(pitch, start, Micros(lasts - later));
            note.gain_db += db;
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

/// Plays `chords` over `spans` in open fifths, two of a bar as one where the
/// chord stays.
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
    tonality: Key,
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
fn sing(span: &Span, voices: Voices, touch: Touch, levels: Levels, notes: &mut Vec<TrackNote>) {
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
        let level = if place == 1 {
            levels.bass
        } else {
            levels.others
        };
        note.gain_db = level - planned;
    }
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
        Figure::Broken | Figure::BassAndChords => LOWEST_ROOT,
        _ => LOWEST_CLOSE_ROOT,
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
        _ => strike(span.start, span.end, &[0, third, fifth]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange;
    use crate::arrange::hands::strikes_of;
    use crate::arrange::testing::{bars, in_key, melody, on, twinkle};
    use crate::arrange::{Chord, ChordKind, Mode};
    use crate::plan::Placement;
    use crate::{Flute, Harp, Harpsichord, Organ, Part, Session, TrackChord};
    use crate::{HarpKind, Instrument, Variation};

    const FIGURES: [Figure; 9] = [
        Figure::Broken,
        Figure::BassAndChords,
        Figure::Held,
        Figure::Hymn,
        Figure::MovingBass,
        Figure::OpenFifths,
        Figure::OpenChords,
        Figure::Rising,
        Figure::StrongAndWeak,
    ];

    /// In C major, with the chords of [`twinkle`].
    fn under_twinkle(track: Track, figure: Figure) -> Track {
        let given = chords_at(&[
            (0, 0, ChordKind::Major),
            (2000, 5, ChordKind::Major),
            (3000, 0, ChordKind::Major),
            (4000, 5, ChordKind::Major),
            (5000, 0, ChordKind::Major),
            (6000, 7, ChordKind::Seventh),
            (7000, 0, ChordKind::Major),
        ]);
        arrange::left_hand(track, &bars(4, 4), figure, &given).unwrap()
    }

    /// In C major, with the chords found.
    fn left_hand(track: Track, bars: &Bars, figure: Figure) -> Track {
        let harmony = in_key(&track, bars, Key::new(0, Mode::Major));
        arrange::left_hand(track, bars, figure, &harmony).unwrap()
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

    #[test]
    fn plays_its_figures() {
        let with = |figure| under_twinkle(twinkle(), figure);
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
        let part = Part::track(&Session::new(48_000).unwrap(), &broken).unwrap();
        assert_eq!(part.held() - part.lead_in(), 48_000 * 8);
    }

    /// An organ's hymn: the bass anew with each chord, a tenor and an alto
    /// that stay held on, all until the melody ends.
    #[test]
    fn plays_a_hymn() {
        let organ = Instrument::Organ(Organ::default());
        assert_eq!(Figure::usual(&organ), Figure::Hymn);
        let song = on(organ, twinkle());
        let played = under_twinkle(song.clone(), Figure::Hymn);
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
        let harp = on(Instrument::Harp(Harp::default()), played.clone());
        let plan = Session::new(48_000).unwrap().plan(&harp).unwrap();
        let level = |p: &Placement| p.gain * p.level;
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
        let piano = under_twinkle(twinkle(), Figure::Hymn);
        assert_eq!(lower(&piano).len(), 8 * 3);
        // Broken on the organ, one note at a time.
        let broken = lower(&under_twinkle(song, Figure::Broken));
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
            let voices = lower(&left_hand(song, &bars(8, micros), Figure::Hymn));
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
        let song = on(harpsichord, twinkle());
        let played = lower(&under_twinkle(song, Figure::MovingBass));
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
        let played = lower(&left_hand(jig, &six, Figure::MovingBass));
        assert_eq!(played[3].1, 1500);
    }

    #[test]
    fn rolls_the_chords_of_a_harp() {
        let harp = Instrument::Harp(Harp::default());
        let song = on(harp, twinkle());
        let played = under_twinkle(song, Figure::Held);
        let first = [(48, 0, 1000), (52, 28, 972), (55, 56, 944)];
        assert_eq!(lower(&played)[..3], first);
    }

    /// Another seed rolls each chord anew, no slower and within what is one chord
    /// to the planner; a harpsichord plays as without.
    #[test]
    fn rolls_a_harps_chords_by_seed() {
        let play = |instrument: Instrument, seed| {
            let song = on(instrument, twinkle()).seed(seed);
            let played = under_twinkle(song.variation(Variation::PerSound), Figure::Held);
            let hand = played.events.iter().filter_map(|event| match event {
                Event::Note(note) if note.hand == Hand::Lower => Some(note.clone()),
                _ => None,
            });
            hand.collect::<Vec<TrackNote>>()
        };
        let harp = || Instrument::Harp(Harp::default());
        let plain = under_twinkle(on(harp(), twinkle()), Figure::Held);
        let mut rolls = Vec::new();
        for seed in 1..40 {
            let played = play(harp(), seed);
            assert_eq!(played, play(harp(), seed));
            assert_eq!(played.len(), lower(&plain).len());
            for chord in played.chunks(3) {
                let at = |i: usize| chord[i].start.0 - chord[0].start.0;
                assert!(at(1) > 5_000 && at(2) - at(1) > 5_000, "{chord:?}");
                assert!(at(1).max(at(2) - at(1)) <= CHORD_SPREAD.0 && at(2) <= 56_000);
                let ends = |note: &TrackNote| note.start.0 + note.length.0;
                assert!(chord.iter().all(|note| ends(note) == ends(&chord[0])));
                // As strong as without, the two lower ones under the highest.
                let powers = [level_under_lead(3).powi(2); 2].into_iter().chain([1.0]);
                let played = chord.iter().zip(powers.clone());
                let played = played.map(|(note, p)| p * 10f64.powf(note.gain_db / 10.0));
                assert!((played.sum::<f64>() - powers.sum::<f64>()).abs() < 1e-9);
                rolls.push((at(1), at(2)));
            }
        }
        let count = rolls.len();
        rolls.sort_unstable();
        rolls.dedup();
        assert!(rolls.len() > count * 9 / 10, "{} of {count}", rolls.len());
        let quill = || Instrument::Harpsichord(Harpsichord::default());
        assert_eq!(play(quill(), 1), play(quill(), 2));
    }

    /// Root, fifth and octave, over a whole bar where the chord stays, and
    /// no third anywhere.
    #[test]
    fn plays_open_fifths_on_a_folk_harp() {
        let harp = Instrument::Harp(Harp::default().kind(HarpKind::Folk));
        let song = on(harp.clone(), twinkle());
        let played = lower(&under_twinkle(song, Figure::OpenFifths));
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
        let waltz = on(harp, melody(&[(76, 3), (79, 3), (72, 3)]));
        let waltz = lower(&left_hand(waltz, &bars(3, 3), Figure::OpenFifths));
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
        let played = left_hand(waltz, &bars(3, 3), Figure::Broken);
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
            let played = lower(&left_hand(jig.clone(), &six, figure));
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
            Figure::OpenChords,
            Figure::Rising,
            Figure::StrongAndWeak,
        ] {
            let played = left_hand(low.clone(), &bars(6, 4), figure);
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
    fn refuses_what_it_cannot_play_under() {
        let song = twinkle();
        let good = bars(4, 4);
        let given = chords_at(&[(0, 0, ChordKind::Major)]);
        let mut single = song.clone();
        single.style = Style::Single;
        let mut two_hands = song.clone();
        let low = TrackNote::new(Pitch::Key(48), Micros(0), Micros(9));
        two_hands.events.push(Event::Note(low.hand(Hand::Lower)));
        let mut early = song.clone();
        let chord = TrackChord::new(vec![Pitch::Key(60)], Micros(-1), Micros(9));
        early.events.push(Event::Chord(chord));
        let flute = on(Instrument::Flute(Flute::default()), song.clone());
        for (track, error) in [
            (flute, HandError::Instrument),
            (single, HandError::Style),
            (two_hands, HandError::LowerHand { at: 14 }),
            (early, HandError::Event { at: 14 }),
        ] {
            let refused = arrange::left_hand(track, &good, Figure::Held, &given);
            assert_eq!(refused, Err(error));
        }
        let play = |bars: &Bars, figure| arrange::left_hand(song.clone(), bars, figure, &given);
        let late = Micros(i64::MAX);
        for bars in [
            Bars::new(Vec::new(), 4),
            Bars::new(vec![Micros(0)], 4),
            Bars::new(vec![Micros(5), Micros(5)], 4),
            Bars::new(vec![Micros(-1), Micros(5)], 4),
            bars(4, 0),
            bars(4, 17),
            bars(4, 4).division(0),
        ] {
            assert_eq!(play(&bars, Figure::Held), Err(HandError::Bars));
        }
        // Nothing to play under is no error.
        let after = Bars::new(vec![Micros(i64::MAX - 1), late], 4);
        assert_eq!(play(&after, Figure::Held).unwrap(), song);
        let nothing = melody(&[]);
        let played = arrange::left_hand(nothing.clone(), &good, Figure::Held, &given);
        assert_eq!(played.unwrap(), nothing);
        let long = Bars::new(vec![Micros(0), late], 16).division(4);
        assert_ne!(play(&long, Figure::Broken).unwrap(), song);
    }

    fn chords_at(chords: &[(i64, u8, ChordKind)]) -> Harmony {
        let chord = |&(ms, root, kind)| (Micros(ms * 1000), Chord::new(root, kind));
        Harmony::new(Key::new(0, Mode::Major), chords.iter().map(chord).collect())
    }

    /// The pitch classes that sound at `at` ms, each once.
    fn classes(notes: &[(u8, i64, i64)], at: i64) -> Vec<u8> {
        let on = notes.iter().filter(|n| n.1 <= at && at < n.1 + n.2);
        let mut classes: Vec<u8> = on.map(|n| n.0 % 12).collect();
        classes.sort_unstable();
        classes.dedup();
        classes
    }

    /// Each beat plays the chord that sounds longest in it, the earlier of two
    /// as long, whatever their order; before the first chord there is nothing.
    #[test]
    fn plays_the_chords_given() {
        let given = chords_at(&[
            (5700, 7, ChordKind::Major),
            (2000, 9, ChordKind::Minor),
            (3000, 2, ChordKind::Minor),
            (3500, 4, ChordKind::Major),
            // Half of 4 to 4.5 s.
            (4250, 12 + 5, ChordKind::Major),
        ]);
        let play = |figure, given: &Harmony| {
            arrange::left_hand(twinkle(), &bars(4, 4), figure, given).unwrap()
        };
        let notes = lower(&play(Figure::Held, &given));
        for (at, expected) in [
            (0, &[][..]),
            (1900, &[]),
            (2000, &[0, 4, 9]),
            (3000, &[2, 5, 9]),
            (3499, &[2, 5, 9]),
            (3500, &[4, 8, 11]),
            (4499, &[4, 8, 11]),
            (4500, &[0, 5, 9]),
            // F until 5.7 s, G for 0.3 s.
            (5499, &[0, 5, 9]),
            (5500, &[2, 7, 11]),
            (7999, &[2, 7, 11]),
        ] {
            assert_eq!(classes(&notes, at), expected, "{at}");
        }
        // One that starts within a beat has all of it.
        let late = chords_at(&[(900, 0, ChordKind::Major)]);
        let notes = lower(&play(Figure::Held, &late));
        assert_eq!(classes(&notes, 499), []);
        assert_eq!(classes(&notes, 500), [0, 4, 7]);
        // Without a chord anywhere the track is as it was.
        for none in [chords_at(&[]), chords_at(&[(8000, 0, ChordKind::Major)])] {
            for figure in FIGURES {
                assert_eq!(play(figure, &none), twinkle());
            }
        }
    }

    /// In bars that are not halved too, as [`chords()`](crate::arrange::chords()) does;
    /// at one and a half beats, on the next.
    #[test]
    fn changes_chord_within_any_bar() {
        let song = melody(&[(76, 3), (74, 3), (72, 3)]);
        let of = |beats: u8, change| {
            let given = chords_at(&[(0, 0, ChordKind::Major), (change, 7, ChordKind::Major)]);
            let bars = bars(9 / i64::from(beats) + 1, beats);
            FIGURES.map(|figure| {
                let played = arrange::left_hand(song.clone(), &bars, figure, &given).unwrap();
                lower(&played)
            })
        };
        for (beats, change, on) in [
            (2, 500, 500),
            (3, 750, 1000),
            (3, 500, 500),
            (5, 1250, 1500),
        ] {
            for (notes, figure) in of(beats, change).iter().zip(FIGURES) {
                let bass = notes.iter().find(|n| n.1 >= on).unwrap();
                assert_eq!(bass.1, on, "{figure:?} {notes:?}");
                if !matches!(figure, Figure::Hymn | Figure::MovingBass) {
                    assert_eq!(bass.0 % 12, 7, "{figure:?} {notes:?}");
                }
                let held = notes.iter().filter(|n| n.1 < on);
                assert!(held.clone().count() > 0);
                assert!(
                    held.clone().all(|n| n.1 + n.2 <= on),
                    "{figure:?} {notes:?}"
                );
            }
        }
    }

    /// Every kind of chord under every figure on every root, with only its
    /// own notes but in a moving bass and where a figure rises; in a hymn all but its fifth.
    #[test]
    fn plays_every_kind_of_chord() {
        for kind in ChordKind::ALL {
            for root in 0..12 {
                let of = kind.quality().map(|above| (root + above) % 12);
                let given = chords_at(&[(0, root, kind)]);
                for figure in FIGURES {
                    let played = arrange::left_hand(twinkle(), &bars(4, 4), figure, &given);
                    let played = played.unwrap();
                    let notes = lower(&played);
                    assert_eq!(notes.iter().map(|n| n.1 + n.2).max(), Some(8000));
                    // A figure that rises steps over the second.
                    let step = matches!(figure, Figure::OpenChords | Figure::Rising);
                    let step = step.then_some((root + 2) % 12);
                    let own = notes
                        .iter()
                        .map(|n| n.0 % 12)
                        .filter(|class| of.contains(class) || step == Some(*class))
                        .count();
                    if figure == Figure::MovingBass {
                        assert!(notes.len() == 21 && 3 * own > notes.len(), "{notes:?}");
                    } else {
                        assert_eq!(own, notes.len(), "{figure:?} {kind:?}");
                    }
                    if figure == Figure::Hymn {
                        for half in 0..8 {
                            let sung = classes(&notes, 1000 * half);
                            for i in [0, 1, 3] {
                                assert!(sung.contains(&of[i]), "{kind:?} {notes:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// Between D minor and C major the bass steps over B in D Dorian,
    /// over B flat in D minor.
    #[test]
    fn moves_the_bass_in_the_key_given() {
        let song = melody(&[(81, 20)]);
        let given = chords_at(&[
            (0, 2, ChordKind::Minor),
            (2000, 0, ChordKind::Major),
            (4000, 2, ChordKind::Minor),
        ]);
        let play = |mode| {
            let given = Harmony::new(Key::new(2, mode), given.chords.clone());
            let played = arrange::left_hand(song.clone(), &bars(5, 4), Figure::MovingBass, &given);
            lower(&played.unwrap())
        };
        for (mode, sixth, other) in [(Mode::Dorian, 11, 10), (Mode::Minor, 10, 11)] {
            let notes = play(mode);
            let has = |class| notes.iter().any(|n| n.0 % 12 == class);
            assert!(has(sixth) && !has(other), "{mode:?} {notes:?}");
        }
    }
}
