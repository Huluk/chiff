//! Where a player adds ornaments unasked.
//!
//! Where trills and mordents go is fitted to the signs in scores typeset by
//! the volunteers of the Mutopia Project (see `CREDITS.md`). How often Irish
//! players cut, strike and roll follows published counts of flute recordings
//! (`doc/planner.md`); where they do is by judgement.

use std::collections::BTreeSet;

use crate::improvise::melody::lead_line;
use crate::{Event, Hand, HarpKind, Instrument, Micros, Ornament, Pitch, Track, TrackNote};

use crate::arrange::bars::Bars;
use crate::plan::ornaments::fits_ornament;
use crate::plan::rules::{key_of, sound_seed};
use crate::random::hash;

/// Which ornaments [`ornaments()`] adds, and where.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OrnamentStyle {
    /// Trills and mordents where composers of the 18th century wrote them:
    /// trills most on dotted and long notes that step down after.
    #[default]
    Classical,
    /// Cuts, strikes and rolls, as in Irish music: cuts most on beats and
    /// between notes of one pitch, rolls on notes of a beat or more.
    Folk,
}

impl OrnamentStyle {
    /// The style that suits `instrument`: folk on the folk harp, else
    /// classical.
    pub fn usual(instrument: &Instrument) -> OrnamentStyle {
        match instrument {
            Instrument::Harp(harp) if harp.kind == HarpKind::Folk => OrnamentStyle::Folk,
            _ => OrnamentStyle::Classical,
        }
    }
}

/// The longest note that is rolled unasked.
const LONGEST_ROLL: Micros = Micros(1_000_000);

/// Ornaments a player adds unasked to `track`, by the place of their notes in
/// [`Track::events`], in the order they sound: to play with
/// [`crate::play_ornaments`], or to look at or change first, or to print as
/// signs.
///
/// `amount` is how many, from 0, none, to 1, many; more than 1 counts as 1,
/// less than 0 and NaN as 0. At a half in [`OrnamentStyle::Folk`] a dance tune
/// has about as many as Irish flute players add, a note in four. `bars` says
/// where the beats are; a note outside them gets no ornament, nor does one too
/// short for it, nor one right after another with one.
///
/// They go on the melody and, in [`OrnamentStyle::Classical`], fewer on a
/// left hand of a harmony that has a line of its own, such as
/// [`Figure::MovingBass`](crate::arrange::Figure::MovingBass): one note at a time, often
/// by step. Chords, whole or broken, get none, and neither does a note under
/// one of the melody that has one.
///
/// Each is drawn by how well it suits its place, from the track's
/// [`Track::seed`], the start and the pitch: the same track gives the same
/// ornaments, another seed others.
///
/// None for a track of another style than a melody or a harmony with a lead,
/// for one whose times the planner refuses, and where the bars are not as
/// [`Bars`] says. The melody of a harmony is its lead; its chord events
/// get none.
pub fn ornaments(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
) -> Vec<(usize, Ornament)> {
    if amount > 0.0 && bars.are_valid() {
        chosen(track, bars, style, amount.min(1.0)).unwrap_or_default()
    } else {
        Vec::new()
    }
}

fn chosen(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
) -> Option<Vec<(usize, Ornament)>> {
    let led = lead_line(track)?;
    let mut melody: Line = Vec::new();
    for (at, event) in track.events.iter().enumerate() {
        if let Event::Note(note) = event
            && led.contains(&(note.start, key_of(note.pitch)))
        {
            melody.push((at, note));
        }
    }
    melody.sort_by_key(|(_, note)| note.start);
    melody.dedup_by_key(|(_, note)| note.start);
    let options = |place: &Place, note: &TrackNote| match style {
        OrnamentStyle::Classical => classical(place, amount),
        OrnamentStyle::Folk => folk(place, note.length, amount),
    };
    let mut chosen = along(&melody, track, bars, options);
    if style == OrnamentStyle::Classical {
        let bass = lower_line(track, &led);
        let options = |place: &Place, _: &TrackNote| classical(place, LOWER * amount);
        let mut lower = along(&bass, track, bars, options);
        // One hand at a time.
        lower.retain(|(_, low)| chosen.iter().all(|(_, high)| !overlap(high.note, low.note)));
        chosen.append(&mut lower);
        chosen.sort_by_key(|(_, ornamented)| ornamented.note.start);
    }
    let placed = chosen.into_iter();
    Some(placed.map(|(at, on)| (at, on.ornament)).collect())
}

/// Notes one after another, each with its place in [`Track::events`].
type Line<'a> = Vec<(usize, &'a TrackNote)>;

/// A note and the ornament chosen for it.
struct Ornamented<'a> {
    note: &'a TrackNote,
    ornament: Ornament,
}

/// Ornaments for `line`, drawn from the `options` of each place, never two in
/// a row.
fn along<'a>(
    line: &Line<'a>,
    track: &Track,
    bars: &Bars,
    options: impl Fn(&Place, &TrackNote) -> [(Ornament, f64); 3],
) -> Vec<(usize, Ornamented<'a>)> {
    let mut chosen = Vec::new();
    let mut after_one = false;
    for (i, &(at, note)) in line.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| line[i].1);
        let next = line.get(i + 1).map(|next| next.1);
        let ornament = place(bars, before, note, next).and_then(|place| {
            let mut draw = draw(track.seed, note.start, note.pitch);
            let drawn = options(&place, note).into_iter().find(|&(_, share)| {
                draw -= share;
                draw < 0.0
            });
            drawn.map(|(ornament, _)| ornament)
        });
        let ornament =
            ornament.filter(|&ornament| !after_one && fits_ornament(track, at, ornament));
        after_one = ornament.is_some();
        chosen.extend(ornament.map(|ornament| (at, Ornamented { note, ornament })));
    }
    chosen
}

/// How many times the odds of a melody's note one of a left hand's line has:
/// in the keyboard scores, notes below G3 have a third of the ornaments that
/// notes from E4 on have at the same lengths.
const LOWER: f64 = 0.34;

/// The least share of the moves of a left hand that are steps, for it to be a
/// line of its own and no broken chord: moving basses made up here have three
/// steps in ten moves or more, broken chords hardly one.
const STEPWISE: f64 = 0.2;

/// How long two notes of a line may sound together, as in a legato.
const LEGATO: i64 = 50_000;

/// The notes of the lower hand but those of the melody, `led`, where they are
/// a line of their own; none where they are chords, whole or broken. Notes
/// that others of the hand sound with, as in a last chord, are left out.
fn lower_line<'a>(track: &'a Track, led: &BTreeSet<(Micros, u8)>) -> Line<'a> {
    let mut lower: Line = Vec::new();
    for (at, event) in track.events.iter().enumerate() {
        if let Event::Note(note) = event
            && note.hand == Hand::Lower
            && !led.contains(&(note.start, key_of(note.pitch)))
        {
            lower.push((at, note));
        }
    }
    lower.sort_by_key(|(_, note)| note.start);
    let count = lower.len();
    let mut line: Line = Vec::new();
    // Where the last of the notes before ends.
    let mut until = i64::MIN;
    for (i, &(at, note)) in lower.iter().enumerate() {
        let end = note.start.0.saturating_add(note.length.0);
        let next = lower.get(i + 1).map_or(i64::MAX, |next| next.1.start.0);
        if until.saturating_sub(LEGATO) <= note.start.0 && end.saturating_sub(LEGATO) <= next {
            line.push((at, note));
        }
        until = until.max(end);
    }
    let steps = line.windows(2).filter(|pair| {
        let [from, to] = [pair[0], pair[1]].map(|(_, note)| key_of(note.pitch));
        (1..=2).contains(&from.abs_diff(to))
    });
    let steps = steps.count() as f64;
    let moves = line.len().saturating_sub(1) as f64;
    if 2 * line.len() <= count || steps < STEPWISE * moves {
        line.clear();
    }
    line
}

/// Whether two notes sound at the same time.
fn overlap(one: &TrackNote, other: &TrackNote) -> bool {
    let ends = |note: &TrackNote| note.start.0.saturating_add(note.length.0);
    one.start.0 < ends(other) && other.start.0 < ends(one)
}

/// Where a note stands in its melody: each an index into [`Odds`]' tables.
struct Place {
    length: usize,
    beat: usize,
    from: usize,
    to: usize,
}

/// On what a note starts.
const BAR: usize = 0;
const BEAT: usize = 1;
const HALF: usize = 2;
const FINE: usize = 3;

/// How the melody moves.
const REST: usize = 0;
const SAME: usize = 1;
const STEP_UP: usize = 2;
const STEP_DOWN: usize = 3;
const LEAP_UP: usize = 4;
const LEAP_DOWN: usize = 5;

/// The lengths told apart, in beats, each up to about the middle between it
/// and the next: a quarter or less, a third, a half, three quarters, one, one
/// and a half, two or more.
const LENGTHS: [f64; 6] = [0.29, 0.42, 0.62, 0.9, 1.25, 1.8];

/// The index of a whole beat in them.
const WHOLE: usize = 4;

/// How far from a beat, in beats, a note is still on it.
const ON_BEAT: f64 = 0.06;

/// How long at most before a bar one is still on it.
const EARLY: Micros = Micros(50_000);

/// The rest, in beats, that parts two notes of the melody.
const PARTED: f64 = 0.25;

/// The place of `note` in `bars`, if it starts in them.
fn place(
    bars: &Bars,
    before: Option<&TrackNote>,
    note: &TrackNote,
    next: Option<&TrackNote>,
) -> Option<Place> {
    // A note played a little early is on its bar.
    let first = bars.starts.first()?;
    let shortest = (bars.starts[1].0 - first.0) as f64 / f64::from(bars.beats);
    let early = (shortest * ON_BEAT).min(EARLY.0 as f64) as i64;
    let bar = bars
        .starts
        .partition_point(|start| start.0 <= note.start.0.saturating_add(early))
        .checked_sub(1)?;
    let (start, end) = (bars.starts[bar], *bars.starts.get(bar + 1)?);
    let beat = (end.0 - start.0) as f64 / f64::from(bars.beats);
    let at = (note.start.0 - start.0) as f64 / beat;
    let near = |x: f64| (x - x.round()).abs() <= ON_BEAT;
    let length = note.length.0 as f64 / beat;
    let moves = |from: &TrackNote, to: &TrackNote| {
        let rest = to.start.0 - from.start.0.saturating_add(from.length.0);
        if rest as f64 > PARTED * beat {
            return REST;
        }
        match i16::from(key_of(to.pitch)) - i16::from(key_of(from.pitch)) {
            0 => SAME,
            1 | 2 => STEP_UP,
            -2 | -1 => STEP_DOWN,
            up if up > 0 => LEAP_UP,
            _ => LEAP_DOWN,
        }
    };
    Some(Place {
        length: LENGTHS.iter().filter(|&&most| length >= most).count(),
        beat: if near(at) && at.round() == 0.0 {
            BAR
        } else if near(at) {
            BEAT
        } else if near(2.0 * at) {
            HALF
        } else {
            FINE
        },
        from: before.map_or(REST, |before| moves(before, note)),
        to: next.map_or(REST, |next| moves(note, next)),
    })
}

/// How likely an ornament is written on a note, in natural logarithms of the
/// odds: the sum of what its place gives.
struct Odds {
    base: f64,
    length: [f64; 7],
    beat: [f64; 4],
    /// From rest, the same note, a step up and down, a leap up and down.
    from: [f64; 6],
    to: [f64; 6],
}

impl Odds {
    fn of(&self, place: &Place) -> f64 {
        self.base
            + self.length[place.length]
            + self.beat[place.beat]
            + self.from[place.from]
            + self.to[place.to]
    }
}

const TRILL: Odds = Odds {
    base: -5.5,
    length: [-1.6, -0.5, -0.8, 1.7, -1.0, 1.6, 0.6],
    beat: [0.5, 0.9, 0.1, -1.5],
    from: [-0.3, 0.3, 0.2, 0.2, -0.7, 0.4],
    to: [0.2, -0.8, 0.6, 2.0, -1.1, -0.8],
};

const MORDENT: Odds = Odds {
    base: -8.2,
    length: [-1.4, -0.2, -0.1, 1.3, 0.9, -0.2, -0.3],
    beat: [0.5, 1.0, -0.2, -1.3],
    from: [-0.1, -1.0, 1.3, -0.8, 0.6, -0.1],
    to: [-0.2, 0.6, 1.3, -0.4, -1.0, -0.3],
};

/// How many times the odds of the scores an amount of 1 has: those count the
/// notes of all parts, and players added more than was written.
const MORE: f64 = 9.0;

/// The ornaments that may go on a note at `place`, and how likely each is.
fn classical(place: &Place, amount: f64) -> [(Ornament, f64); 3] {
    let share = |odds: &Odds| {
        let odds = MORE * amount * odds.of(place).exp();
        odds / (1.0 + odds)
    };
    let trill = share(&TRILL);
    [
        (Ornament::Trill, trill),
        (Ornament::Mordent, (1.0 - trill) * share(&MORDENT)),
        (Ornament::Roll, 0.0),
    ]
}

/// As [`classical`], in Irish music.
fn folk(place: &Place, length: Micros, amount: f64) -> [(Ornament, f64); 3] {
    let more = 2.0 * amount;
    let on_beat = matches!(place.beat, BAR | BEAT);
    let roll = if on_beat && place.length >= WHOLE && length <= LONGEST_ROLL {
        0.45
    } else {
        0.0
    };
    let cut = match (place.beat, place.from) {
        (_, SAME) => 0.45,
        (HALF | FINE, _) => 0.08,
        _ => 0.3,
    };
    let strike = match place.from {
        // It would be the note before again.
        STEP_UP => 0.0,
        SAME | STEP_DOWN | LEAP_DOWN => 0.09,
        _ => 0.05,
    };
    let left = 1.0 - (more * roll).min(1.0);
    [
        (Ornament::Roll, more * roll),
        (Ornament::Cut, left * more * cut),
        (Ornament::Strike, left * more * strike),
    ]
}

/// A number from 0 to below 1 that decides on an ornament, the same for the
/// same seed, start and pitch on every platform.
fn draw(seed: u64, start: Micros, pitch: Pitch) -> f64 {
    const STEP: f64 = 1.0 / (1u64 << 53) as f64;
    (hash(sound_seed(seed, start, &[pitch])) >> 11) as f64 * STEP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::Figure;
    use crate::improvise::{expression, rubato};
    use crate::{
        Clarinet, Flute, Harp, Harpsichord, InstrumentKind, Lead, Organ, Part, Piano, Session,
        Style, TrackChord, Voice, play_ornaments,
    };

    fn left_hand(track: Track, bars: &Bars, figure: Figure) -> Track {
        let key = crate::arrange::guess_key(&track, bars).unwrap();
        let harmony = crate::arrange::harmonize(&track, bars, key).unwrap();
        crate::arrange::left_hand(track, bars, figure, &harmony).unwrap()
    }

    /// Notes of `keys` and lengths in eighths of `eighth` µs.
    fn melody(instrument: Instrument, eighth: i64, notes: &[(u8, i64)]) -> Track {
        let mut at = 0;
        let mut events = Vec::new();
        for &(key, eighths) in notes {
            let (start, length) = (Micros(at * eighth), Micros(eighths * eighth));
            events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
            at += eighths;
        }
        Track::new(instrument, Style::Melody, events)
    }

    /// The first half of The Irish Washerwoman, in G, without its upbeat.
    fn jig() -> Vec<(u8, i64)> {
        [
            71, 67, 67, 62, 67, 67, 71, 67, 71, 74, 72, 71, 72, 69, 69, 64, 69, 69, 72, 69, 72, 76,
            74, 72, 71, 67, 67, 62, 67, 67, 71, 67, 71, 74, 72, 71, 72, 71, 72, 69, 74, 72,
        ]
        .into_iter()
        .map(|key| (key, 1))
        .chain([(71, 1), (67, 1), (67, 1), (67, 3)])
        .collect()
    }

    fn harp() -> Instrument {
        Instrument::Harp(Harp::default().kind(HarpKind::Folk))
    }

    /// About as many as counted in Irish flute playing at a half: 15 notes in
    /// 100 cut, 4 struck, and in tunes with longer notes 6 rolled.
    #[test]
    fn adds_about_as_many_as_irish_players() {
        let mut tune = jig();
        // Some long notes, as other jigs and reels have.
        for at in [36, 30, 24, 12, 6] {
            tune.splice(at..at + 3, [(tune[at].0, 3)]);
        }
        let bars = Bars::new((0..=8).map(|i| Micros(i * 1_080_000)).collect(), 2).division(3);
        let count = |amount: f64| {
            let mut count = [0.0; 3];
            for seed in 0..200 {
                let track = melody(harp(), 180_000, &tune).seed(seed);
                for (_, ornament) in ornaments(&track, &bars, OrnamentStyle::Folk, amount) {
                    count[match ornament {
                        Ornament::Cut => 0,
                        Ornament::Strike => 1,
                        Ornament::Roll => 2,
                        other => panic!("{other:?}"),
                    }] += 0.5 / tune.len() as f64;
                }
            }
            count
        };
        let [cuts, strikes, rolls] = count(0.5);
        eprintln!("{cuts} {strikes} {rolls}");
        assert!((12.0..18.0).contains(&cuts), "{cuts}");
        assert!((3.0..6.0).contains(&strikes), "{strikes}");
        assert!((4.0..8.0).contains(&rolls), "{rolls}");
        let sum = |amount| count(amount).iter().sum::<f64>();
        assert!(sum(0.2) < sum(0.5) && sum(0.5) < sum(1.0));
        assert_eq!(sum(0.0), 0.0);
    }

    /// Trills come where a melody steps down after a dotted note on a beat.
    #[test]
    fn trills_where_composers_do() {
        let mut tune = Vec::new();
        for _ in 0..4 {
            tune.extend([
                (67, 2),
                (72, 2),
                (74, 3),
                (72, 1),
                (71, 2),
                (67, 2),
                (69, 2),
                (74, 2),
            ]);
        }
        let bars = Bars::new((0..=8).map(|i| Micros(i * 2_000_000)).collect(), 4);
        let instrument = Instrument::Harpsichord(Harpsichord::default());
        assert_eq!(OrnamentStyle::usual(&instrument), OrnamentStyle::Classical);
        assert_eq!(OrnamentStyle::usual(&harp()), OrnamentStyle::Folk);
        let (mut dotted, mut all) = (0, 0);
        for seed in 0..50 {
            let track = melody(instrument.clone(), 250_000, &tune).seed(seed);
            let chosen = ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
            all += chosen.len();
            dotted += chosen.iter().filter(|(at, _)| at % 8 == 2).count();
            assert!(chosen.windows(2).all(|pair| pair[0].0 + 1 < pair[1].0));
            let again = ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
            assert_eq!(chosen, again);
        }
        assert!(dotted > 100 && 2 * dotted > all, "{dotted} of {all}");
    }
    /// What it plays, the planner takes, on every instrument and in both
    /// styles, over a left hand, with an expression and a rubato.
    #[test]
    fn is_planned_on_every_instrument() {
        let bars = Bars::new((0..=8).map(|i| Micros(i * 1_800_000)).collect(), 2).division(3);
        for instrument in [
            harp(),
            Instrument::Piano(Piano::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Organ(Organ::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::Voice(Voice::new(crate::Singer::male())),
        ] {
            for harmony in [false, true] {
                let kind = instrument.kind();
                if harmony && kind == InstrumentKind::Voice {
                    continue;
                }
                let mut track = melody(instrument.clone(), 300_000, &jig());
                if harmony {
                    track.style = Style::Harmony(Lead::Highest);
                    track.tempo_factor = 0.6;
                    let low = TrackNote::new(Pitch::Key(50), Micros(0), Micros(900_000));
                    track.events.push(Event::Note(low.hand(Hand::Lower)));
                }
                let timing = rubato(&track, 0.5);
                for style in [OrnamentStyle::Classical, OrnamentStyle::Folk] {
                    let chosen = ornaments(&track, &bars, style, 1.0);
                    assert!(!chosen.is_empty() && chosen.iter().all(|&(at, _)| at < 46));
                    let played = play_ornaments(expression(track.clone(), 0.5), &chosen, None);
                    assert!(played.events.len() > track.events.len());
                    let session = Session::new(48_000).unwrap();
                    let part = Part::track(&session, &timing.apply(played));
                    match part {
                        Ok(part) => assert!(part.samples() > 48_000 * 10),
                        // Its data is not here.
                        Err(crate::Error::MissingData(_)) => {}
                        Err(error) => panic!("{kind:?} {style:?}: {error}"),
                    }
                }
            }
        }
    }

    #[test]
    fn leaves_what_it_cannot_ornament() {
        let good = Bars::new(vec![Micros(0), Micros(2_000_000)], 4);
        let tune = melody(harp(), 500_000, &[(64, 1), (64, 1), (62, 2)]);
        let none = |track: &Track, bars: &Bars, amount| {
            assert_eq!(ornaments(track, bars, OrnamentStyle::Folk, amount), []);
        };
        assert!(!ornaments(&tune, &good, OrnamentStyle::Folk, 9.0).is_empty());
        for amount in [0.0, -1.0, f64::NAN] {
            none(&tune, &good, amount);
        }
        none(&tune, &Bars::new(vec![Micros(0)], 4), 1.0);
        let outside = Bars::new(vec![Micros(9_000_000), Micros(i64::MAX)], 4);
        none(&tune, &outside, 1.0);
        let asked = [(0, Ornament::Roll), (usize::MAX, Ornament::Roll)];
        let mut early = tune.clone();
        early.events.truncate(1);
        let Event::Note(note) = &mut early.events[0] else {
            panic!()
        };
        note.start = Micros(-1);
        let mut single = tune.clone();
        single.style = Style::Single;
        let chord = TrackChord::new(vec![Pitch::Key(60)], Micros(0), Micros(900_000));
        let chord = Track::new(harp(), Style::Melody, vec![Event::Chord(chord)]);
        let [slow, broken] = [1e-300, f64::NAN].map(|factor| {
            let mut track = tune.clone();
            track.style = Style::Harmony(Lead::Highest);
            track.tempo_factor = factor;
            track
        });
        for track in [early, single, chord, slow, broken] {
            none(&track, &good, 1.0);
            assert_eq!(
                play_ornaments(track.clone(), &asked, None).events,
                track.events
            );
        }
    }

    /// A left hand with a line of its own gets some, chords and a folk style
    /// none, and the melody keeps those it has alone.
    #[test]
    fn ornaments_a_line_of_the_left_hand() {
        let tune = [
            (67, 2),
            (72, 2),
            (74, 3),
            (72, 1),
            (71, 2),
            (67, 2),
            (69, 2),
            (74, 2),
            (76, 4),
            (74, 2),
            (72, 2),
            (71, 3),
            (69, 1),
            (67, 4),
            (72, 8),
        ];
        let square = Bars::new((0..=5).map(|i| Micros(i * 2_400_000)).collect(), 4);
        let compound = Bars::new((0..=8).map(|i| Micros(i * 1_800_000)).collect(), 2).division(3);
        for instrument in [
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Organ(Organ::default()),
        ] {
            for (tune, bars) in [(&tune[..], &square), (&jig(), &compound)] {
                let alone = melody(instrument.clone(), 300_000, tune);
                for figure in [
                    Figure::Broken,
                    Figure::BassAndChords,
                    Figure::Held,
                    Figure::Hymn,
                    Figure::MovingBass,
                    Figure::OpenFifths,
                ] {
                    let both = left_hand(alone.clone(), bars, figure);
                    let led = lead_line(&both).unwrap();
                    let line = lower_line(&both, &led).len();
                    assert_eq!(line > 0, figure == Figure::MovingBass, "{figure:?} {line}");
                }
                let both = left_hand(alone.clone(), bars, Figure::MovingBass);
                let (mut upper, mut lower) = (0, 0);
                for seed in 0..50 {
                    let (alone, both) = (alone.clone().seed(seed), both.clone().seed(seed));
                    let classical = OrnamentStyle::Classical;
                    let chosen = ornaments(&both, bars, classical, 1.0);
                    let (high, low): (Vec<_>, Vec<_>) =
                        chosen.iter().partition(|(at, _)| *at < tune.len());
                    assert_eq!(high, ornaments(&alone, bars, classical, 1.0));
                    let note = |at: usize| match &both.events[at] {
                        Event::Note(note) => note,
                        other => panic!("{other:?}"),
                    };
                    for (at, _) in &low {
                        assert!(high.iter().all(|(on, _)| !overlap(note(*at), note(*on))));
                    }
                    let sounds =
                        |pair: &[(usize, Ornament)]| note(pair[0].0).start <= note(pair[1].0).start;
                    assert!(chosen.windows(2).all(sounds));
                    upper += high.len();
                    lower += low.len();
                    let folk = ornaments(&both, bars, OrnamentStyle::Folk, 1.0);
                    assert!(folk.iter().all(|(at, _)| *at < tune.len()));
                }
                assert!(0 < lower && lower < upper, "{lower} {upper}");
            }
        }
    }

    #[test]
    fn draws_evenly() {
        let draws: Vec<f64> = (0..100_000)
            .map(|i| draw(i % 7, Micros(i as i64 * 1000), Pitch::Key((i % 128) as u8)))
            .collect();
        assert!(draws.iter().all(|x| (0.0..1.0).contains(x)));
        let mean = draws.iter().sum::<f64>() / 1e5;
        assert!((mean - 0.5).abs() < 0.005, "{mean}");
    }
}
