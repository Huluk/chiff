//! How unevenly notes are struck or plucked. Of a chord: how hard each one
//! is drawn once, and its loudness and its emphasis follow from it, and on
//! keys when it sounds.
//!
//! A key struck harder reaches its string sooner, so the louder notes of a
//! chord tend to come first (Repp 1996, Goebl 2001). A string sounds when the
//! finger leaves it, however hard. How much is set by judgement. A note alone
//! is as loud as it was, a little sooner or later.

use std::collections::{BTreeMap, BTreeSet};

use crate::improvise::expression::{emphasised_by, raised};
use crate::improvise::melody::Melody;
use crate::instrument::{Capability, InstrumentKind};
use crate::plan::harmony::CHORD_SPREAD;
use crate::plan::rules::{as_timed, key_of, sound_seed};
use crate::plan::track::{Event, Style, Track};
use crate::random::{Random, bell, seed_for};
use crate::time::Micros;

/// How unevenly an instrument is played at a strength of 1.
struct Manner {
    /// The standard deviation of how loud a note is, in dB.
    level_db: f64,
    /// That of when it starts, in µs, and the most it starts sooner or later.
    /// With a melody 16 ms ahead, as of a rubato at a strength of 1, a chord
    /// is still one to the planner.
    apart: f64,
    most_apart: f64,
    /// How much of when a note starts is due to how hard it is struck, and how
    /// much is chance; their squares add up to about 1.
    by_strength: f64,
    by_chance: f64,
}

const PIANO: Manner = Manner {
    level_db: 2.0,
    apart: 8_000.0,
    most_apart: 14_000.0,
    by_strength: 0.85,
    by_chance: 0.5,
};

/// Keys that sound as loud however they are struck.
const PLAIN_KEYS: Manner = Manner {
    level_db: 0.0,
    ..PIANO
};

/// Strings plucked by fingers. At a half they are as far apart as those of a
/// harp's chord event.
const PLUCKED: Manner = Manner {
    level_db: 3.0,
    apart: 6_000.0,
    most_apart: 12_000.0,
    by_strength: 0.0,
    by_chance: 1.0,
};

/// The standard deviation of when a note struck alone starts, in µs, at a
/// strength of 1, and the most it starts sooner or later. The times between
/// the notes of a run then have one of 9 ms, about as in the scales of eight
/// professional pianists (van Vugt, Jabusch and Altenmüller 2013), whom
/// listeners find even up to about 10 ms.
const ALONE: f64 = 7_000.0;
const MOST_ALONE: f64 = 2.0 * ALONE;

impl Manner {
    /// None on an instrument that sounds one note at a time.
    fn of(kind: InstrumentKind) -> Option<Manner> {
        match kind {
            InstrumentKind::Piano => Some(PIANO),
            InstrumentKind::Organ | InstrumentKind::Harpsichord => Some(PLAIN_KEYS),
            InstrumentKind::Guitar | InstrumentKind::Harp | InstrumentKind::PluckedCello => {
                Some(PLUCKED)
            }
            _ => None,
        }
    }
}

/// Apart from what the expression draws for the same note.
const SEED: i64 = 71;

/// The room a chord or a note alone has to start sooner and later.
struct Room {
    alone: bool,
    sooner: i64,
    later: i64,
}

/// What a note is played with: how much louder, in dB, and how much later.
struct Touch {
    db: f64,
    later: f64,
}

impl Touch {
    /// Of the note `key` of `track` from `start`, the same for both hands.
    fn drawn(track: &Track, manner: &Manner, start: Micros, key: u8, strength: f64) -> Touch {
        let seed = sound_seed(track.seed, start, &[crate::Pitch::Key(key)]);
        let mut random = Random::new(seed_for(SEED, seed as i64));
        let (hard, chance) = (bell(&mut random), bell(&mut random));
        let share = manner.by_chance * chance - manner.by_strength * hard;
        let later = strength * manner.apart * share;
        let most = strength * manner.most_apart;
        Touch {
            db: strength * manner.level_db * hard,
            later: later.clamp(-most, most),
        }
    }
}

/// How much later a note struck alone starts, from `start` on `key`.
fn alone(track: &Track, start: Micros, key: u8, strength: f64) -> f64 {
    let seed = sound_seed(track.seed, start, &[crate::Pitch::Key(key)]);
    let mut random = Random::new(seed_for(SEED, seed as i64));
    let most = strength * MOST_ALONE;
    (strength * ALONE * bell(&mut random)).clamp(-most, most)
}

/// `track` with its notes struck unevenly, if it is one to have it.
pub(super) fn uneven(track: &Track, strength: f64) -> Option<Track> {
    let manner = Manner::of(track.instrument.kind())?;
    let loud = manner.level_db > 0.0;
    let lined = match track.style {
        Style::Melody => true,
        Style::Harmony(_) => false,
        _ => return None,
    };
    let melody = Melody::of(track)?.led().unwrap_or_default();
    let emphasised = loud && track.instrument.supports(Capability::Emphasis);
    let rooms = rooms(track);
    // A melody's times are played as they are.
    let factor = if lined { 1.0 } else { track.tempo_factor };
    let mut track = track.clone();
    // Where a key is struck sooner than written: a note of it that ends there
    // is let go before.
    let mut sooner: BTreeMap<(u8, Micros), Micros> = BTreeMap::new();
    // Where a note alone starts instead: what ends there goes on up to it.
    let mut lone: BTreeMap<Micros, Micros> = BTreeMap::new();
    let mut starts: Vec<Option<Micros>> = Vec::with_capacity(track.events.len());
    for i in 0..track.events.len() {
        let Event::Note(note) = &track.events[i] else {
            starts.push(None);
            continue;
        };
        let (start, key) = (note.start, key_of(note.pitch));
        let steady = |room: &&Room| !room.alone && melody.contains(&(start, key));
        let Some(room) = rooms.get(&start).filter(|room| !steady(room)) else {
            starts.push(None);
            continue;
        };
        let touch = if room.alone {
            Touch {
                db: 0.0,
                later: alone(&track, start, key, strength),
            }
        } else {
            Touch::drawn(&track, &manner, start, key, strength)
        };
        let by = as_timed(Micros(touch.later.round() as i64), factor);
        let late = room.later.min(note.length.0 / 2);
        let moved = Micros(start.0.saturating_add(by.0.clamp(-room.sooner, late)));
        if moved < start {
            sooner.insert((key, start), moved);
        }
        starts.push(Some(moved));
        if room.alone {
            lone.insert(start, moved);
            continue;
        }
        let Event::Note(note) = &mut track.events[i] else {
            continue;
        };
        if let Some(db) = raised(note.gain_db, touch.db).filter(|_| loud) {
            note.gain_db = db;
            if emphasised {
                note.emphasis = emphasised_by(touch.db, note.emphasis);
            }
        }
    }
    let within = as_timed(CHORD_SPREAD, factor).0;
    for (event, moved) in track.events.iter_mut().zip(starts) {
        let Event::Note(note) = event else {
            continue;
        };
        let (written, key) = (note.start, key_of(note.pitch));
        let end = Micros(written.0.saturating_add(note.length.0));
        let soon = Micros(end.0.saturating_add(within));
        let mut ends = lone.get(&end).copied().unwrap_or(end);
        let again = sooner.range((key, end)..=(key, soon));
        // In a melody no note may reach into the next, whatever its key.
        let next = lone.range(end..=soon).filter(|_| lined);
        let next = next.map(|(at, &struck)| (*at, struck));
        for (at, struck) in again.map(|((_, at), &struck)| (*at, struck)).chain(next) {
            if at > written {
                ends = ends.min(struck);
            }
        }
        let start = moved.unwrap_or(written);
        if start != written || ends != end {
            note.start = start;
            note.length = Micros((ends.0 - start.0).max(1));
        }
    }
    Some(track)
}

/// The notes of `track` struck alone and its chords whose notes all start at
/// once, by their start, and how far they may move without meeting the ones before and after. Notes
/// written apart are as uneven as they are meant to be.
fn rooms(track: &Track) -> BTreeMap<Micros, Room> {
    let mut keys: BTreeMap<Micros, BTreeSet<u8>> = BTreeMap::new();
    // Where a chord event starts; what is struck with it is not alone.
    let mut struck: BTreeSet<Micros> = BTreeSet::new();
    for event in &track.events {
        match event {
            Event::Note(note) => {
                let at = keys.entry(note.start).or_default();
                at.insert(key_of(note.pitch));
            }
            Event::Chord(chord) => {
                keys.entry(chord.start).or_default();
                struck.insert(chord.start);
            }
            Event::Hit(_) => {}
        }
    }
    let lined = track.style == Style::Melody;
    let spread = match lined {
        true => CHORD_SPREAD.0,
        false => as_timed(CHORD_SPREAD, track.tempo_factor).0,
    };
    let starts: Vec<Micros> = keys.keys().copied().collect();
    // Half of what is left between two chords that stay two.
    let half = |from: Micros, to: Micros| (to.0 - from.0 - spread - 1) / 2;
    let mut rooms = BTreeMap::new();
    for (i, (&start, keys)) in keys.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| half(starts[i], start));
        let after = starts.get(i + 1).map(|&next| half(start, next));
        // Of a chord written apart, too.
        let apart = before.is_some_and(|room| room < 0) || after.is_some_and(|room| room < 0);
        let alone = keys.len() == 1 && !struck.contains(&start);
        if apart || !(alone || keys.len() > 1 && !lined) {
            continue;
        }
        let room = Room {
            alone,
            sooner: before.unwrap_or(i64::MAX).min(start.0),
            later: after.unwrap_or(i64::MAX),
        };
        rooms.insert(start, room);
    }
    rooms
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::improvise::{RubatoStyle, rubato, unevenness};
    use crate::{
        Flute, Guitar, Hand, Harp, Harpsichord, Instrument, Lead, Organ, Piano, Pitch, Session,
        TrackChord, TrackNote, Variation,
    };

    const BEAT: i64 = 500_000;

    fn note(key: u8, start: i64, length: i64) -> Event {
        Event::Note(TrackNote::new(
            Pitch::Key(key),
            Micros(start),
            Micros(length),
        ))
    }

    /// The same chord of four, 100 times.
    fn chords(instrument: Instrument, lead: Lead) -> Track {
        let events = (0..100).flat_map(|i| [48, 55, 60, 64].map(|key| note(key, i * BEAT, BEAT)));
        Track::new(instrument, Style::Harmony(lead), events.collect()).seed(3)
    }

    fn piano(lead: Lead) -> Track {
        chords(Instrument::Piano(Piano::default()), lead)
    }

    fn notes(track: &Track) -> Vec<&TrackNote> {
        let notes = track.events.iter().filter_map(|event| match event {
            Event::Note(note) => Some(note),
            _ => None,
        });
        notes.collect()
    }

    /// How much later each note starts than in `written`, in ms.
    fn later(played: &Track, written: &Track) -> Vec<f64> {
        let pairs = notes(played).into_iter().zip(notes(written));
        pairs
            .map(|(p, w)| (p.start.0 - w.start.0) as f64 / 1000.0)
            .collect()
    }

    fn deviation(values: &[f64]) -> f64 {
        (values.iter().map(|x| x * x).sum::<f64>() / values.len() as f64).sqrt()
    }

    #[test]
    fn strikes_harder_keys_louder_and_sooner() {
        let written = piano(Lead::Equal);
        let mut before = 0.0;
        for strength in [0.5, 1.0] {
            let played = unevenness(written.clone(), strength);
            // But for the first, that has no room before it.
            let apart = &later(&played, &written)[4..];
            let levels: Vec<f64> = notes(&played)[4..].iter().map(|n| n.gain_db).collect();
            assert!(apart.iter().all(|x| x.abs() <= 14.0 * strength));
            assert!(levels.iter().all(|x| x.abs() <= 4.0 * strength));
            let (time, level) = (deviation(apart), deviation(&levels));
            assert!(
                time > before && (5.0..9.0).contains(&(time / strength)),
                "{time}"
            );
            assert!((1.5..2.2).contains(&(level / strength)), "{level}");
            let both: f64 = apart.iter().zip(&levels).map(|(a, b)| a * b).sum();
            let together = both / apart.len() as f64 / time / level;
            assert!((-0.95..-0.7).contains(&together), "{together}");
            before = time;
        }
        let played = unevenness(written, 1.0);
        for note in notes(&played) {
            assert_eq!(note.emphasis, emphasised_by(note.gain_db, 0.0));
        }
        assert!(notes(&played).iter().any(|n| n.emphasis > 0.0));
        Session::new(48_000).unwrap().plan(&played).unwrap();
    }

    #[test]
    fn keeps_the_melody_steady() {
        let written = piano(Lead::Highest);
        let played = unevenness(written.clone(), 1.0);
        let moved = notes(&played).into_iter().zip(notes(&written));
        for (played, written) in moved {
            if written.pitch == Pitch::Key(64) {
                assert_eq!(played, written);
            }
        }
        assert_ne!(played, written);
    }

    /// On keys that sound as loud however they are struck.
    #[test]
    fn moves_only_the_time_of_organ_and_harpsichord() {
        for instrument in [
            Instrument::Organ(Organ::default()),
            Instrument::Harpsichord(Harpsichord::default()),
        ] {
            let written = chords(instrument, Lead::Highest);
            let played = unevenness(written.clone(), 1.0);
            assert!(later(&played, &written).iter().any(|x| *x > 5.0));
            assert!(
                notes(&played)
                    .iter()
                    .all(|n| n.gain_db == 0.0 && n.emphasis == 0.0)
            );
        }
    }

    /// A string does not sound sooner the harder it is plucked.
    #[test]
    fn plucks_strings_apart_and_unlike() {
        for instrument in [
            Instrument::Guitar(Guitar::default()),
            Instrument::Harp(Harp::default()),
        ] {
            let written = chords(instrument, Lead::Equal);
            let played = unevenness(written.clone(), 1.0);
            let apart = &later(&played, &written)[4..];
            let levels: Vec<f64> = notes(&played)[4..].iter().map(|n| n.gain_db).collect();
            assert!(apart.iter().all(|x| x.abs() <= 12.0));
            let (time, level) = (deviation(apart), deviation(&levels));
            assert!((4.5..6.0).contains(&time), "{time}");
            assert!((2.3..3.0).contains(&level), "{level}");
            let both: f64 = apart.iter().zip(&levels).map(|(a, b)| a * b).sum();
            let together = both / apart.len() as f64 / time / level;
            assert!(together.abs() < 0.15, "{together}");
            assert!(notes(&played).iter().any(|n| n.emphasis != 0.0));
            Session::new(48_000).unwrap().plan(&played).unwrap();
        }
    }

    /// Ends stay, but where the same key is struck again sooner.
    #[test]
    fn lets_a_key_go_before_it_is_struck_again() {
        let written = piano(Lead::Equal);
        let played = unevenness(written.clone(), 1.0);
        let played = notes(&played);
        for (i, note) in played.iter().enumerate() {
            let end = note.start.0 + note.length.0;
            let written = (i as i64 / 4 + 1) * BEAT;
            let next = played.get(i + 4).map_or(written, |n| n.start.0);
            assert_eq!(end, written.min(next));
        }
    }

    #[test]
    fn goes_by_strength_and_seed() {
        let track = piano(Lead::Highest);
        for none in [0.0, -1.0, f64::NAN] {
            assert_eq!(unevenness(track.clone(), none), track);
        }
        let played = unevenness(track.clone(), 1.0);
        assert_eq!(unevenness(track.clone(), 9.0), played);
        assert_ne!(unevenness(track.clone().seed(4), 1.0).events, played.events);
        let varied = track.variation(Variation::PerSound);
        assert_eq!(unevenness(varied, 1.0).events, played.events);
    }

    #[test]
    fn leaves_what_it_cannot_shape() {
        let piano = |events| {
            let harmony = Style::Harmony(Lead::Equal);
            Track::new(Instrument::Piano(Piano::default()), harmony, events)
        };
        let chord = TrackChord::new(
            vec![Pitch::Key(60), Pitch::Key(64)],
            Micros(0),
            Micros(BEAT),
        );
        let mut single = chords(Instrument::Piano(Piano::default()), Lead::Equal);
        single.style = Style::Single;
        for track in [
            piano(Vec::new()),
            // Written apart.
            piano(vec![
                note(60, BEAT, BEAT),
                note(64, BEAT, BEAT),
                note(67, BEAT + 20_000, BEAT),
            ]),
            piano(vec![Event::Chord(chord)]),
            // Refused by the planner.
            piano(vec![note(60, -1, BEAT), note(64, -1, BEAT)]),
            piano(vec![note(60, 0, 0), note(64, 0, 0)]),
            single,
            chords(Instrument::Flute(Flute::default()), Lead::Equal),
        ] {
            assert_eq!(unevenness(track.clone(), 1.0), track);
        }
        let bad = piano(vec![note(60, 0, BEAT), note(64, 0, BEAT)]).tempo_factor(f64::NAN);
        assert_eq!(unevenness(bad.clone(), 1.0).events, bad.events);
        let far = piano(vec![note(60, i64::MAX, i64::MAX), note(64, i64::MAX, 1)]);
        unevenness(far.tempo_factor(1e-300), 1.0);
    }

    /// Alone, a note of a run starts a little sooner or later, the one before
    /// it ends there, and no more changes: in a melody and a harmony alike.
    #[test]
    fn plays_a_run_a_little_unevenly() {
        for instrument in [
            Instrument::Piano(Piano::default()),
            Instrument::Organ(Organ::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Harp(Harp::default()),
        ] {
            // Some a little apart from the next.
            let lasts = |i: i64| 150_000 - if i % 3 == 0 { 2_000 } else { 0 };
            let run = (0..400).map(|i| note(60 + (i % 8) as u8, i * 150_000, lasts(i)));
            let run: Vec<Event> = run.collect();
            for style in [Style::Melody, Style::Harmony(Lead::Highest)] {
                let written = Track::new(instrument.clone(), style.clone(), run.clone());
                let played = unevenness(written.clone(), 1.0);
                let apart = &later(&played, &written)[1..];
                assert!(apart.iter().all(|x| x.abs() <= 14.0));
                assert!((5.5..7.0).contains(&deviation(apart)));
                let pairs = notes(&played);
                for (i, pair) in (0..).zip(pairs.windows(2)) {
                    let gap = pair[1].start.0 - pair[0].start.0 - pair[0].length.0;
                    if i % 3 != 0 {
                        assert_eq!(gap, 0);
                    } else if style == Style::Melody {
                        assert!(gap >= 0, "{gap}");
                    }
                    assert_eq!((pair[0].gain_db, pair[0].emphasis), (0.0, 0.0));
                }
                // The organ's data is not here.
                if !matches!(instrument, Instrument::Organ(_)) {
                    Session::new(48_000).unwrap().plan(&played).unwrap();
                }
            }
        }
    }

    /// Quick chords stay as many as they are, and a key both hands strike
    /// one.
    #[test]
    fn keeps_chords_apart_and_whole() {
        for apart in [31_000, 40_000, 60_000] {
            let events = (0..100).flat_map(|i| [60, 64].map(|key| note(key, i * apart, apart)));
            let piano = Instrument::Piano(Piano::default());
            let track = Track::new(piano, Style::Harmony(Lead::Equal), events.collect());
            let played = unevenness(track, 1.0);
            let starts: Vec<i64> = notes(&played).iter().map(|n| n.start.0).collect();
            for pair in starts.chunks(2).collect::<Vec<_>>().windows(2) {
                let last = pair[0].iter().max().unwrap();
                assert!(pair[1].iter().min().unwrap() - last > CHORD_SPREAD.0);
            }
        }
        let mut track = piano(Lead::Equal);
        let lower = TrackNote::new(Pitch::Key(60), Micros(BEAT), Micros(BEAT)).hand(Hand::Lower);
        track.events.push(Event::Note(lower));
        let played = unevenness(track, 1.0);
        let played = notes(&played);
        assert_eq!(played[6].start, played[400].start);
        assert_eq!(played[6].gain_db, played[400].gain_db);
    }

    /// With the melody ahead by a rubato, a chord is still one: its melody
    /// starts 30 ms before the next of it at most.
    #[test]
    fn stays_a_chord_in_a_rubato() {
        for (factor, spread) in [(1.0, 30_000), (2.0, 15_000)] {
            let written = piano(Lead::Highest).tempo_factor(factor);
            for lead in [Micros(16_000), Micros(30_000)] {
                let style = RubatoStyle::new(1.0).melody_lead(lead);
                let rubato = rubato(&written, style);
                let played = rubato.apply(unevenness(written.clone(), 1.0));
                for chord in notes(&played)[4..].chunks(4) {
                    let mut starts: Vec<i64> = chord.iter().map(|n| n.start.0).collect();
                    starts.sort_unstable();
                    assert!(
                        starts.windows(2).all(|w| w[1] - w[0] <= spread),
                        "{starts:?}"
                    );
                }
            }
        }
    }
}
