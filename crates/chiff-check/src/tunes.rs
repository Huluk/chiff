//! Tunes played with ornaments and an expression, listened to note by note:
//! which note of the tune is softer or louder than both its neighbours, or
//! weak where it starts.
//!
//! Each note is compared with the same note played alone and without expression,
//! so that what differs from key to key counts for nothing.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::sync::Mutex;

use chiff::arrange::{
    Bars, Harmony, OrnamentStyle, fingerstyle, ornaments, track_chords, track_key,
};
use chiff::{
    Clarinet, Event, Flute, Guitar, GuitarKind, Harp, Harpsichord, Instrument, Micros, Part, Piano,
    Pitch, Session, Singer, Style, Timeline, Track, TrackNote, Voice, improvise, play_ornaments,
};

use crate::faults::{db, rms};

const RATE: u32 = 48_000;

/// The expression's strength: the one it is meant for.
const STRENGTH: f64 = 0.5;

/// From how far on a note is listed, in dB. Lars heard one of Greensleeves on a guitar as
/// too quiet (December 2026) that lay 1.1 dB below its neighbours, as measured here.
const HEARD_DB: f64 = 1.0;

/// How much of a note its level is taken over, in µs.
const BODY: i64 = 140_000;

/// Where a note's start is listened to, in µs: a string lost its first 14 ms
/// where another one, let go too early, cancelled it.
const START: (i64, i64) = (3_000, 14_000);

/// The partials a note is followed by under an accompaniment.
const PARTIALS: u32 = 3;

/// A rest from this on parts two notes, in µs.
const REST: i64 = 60_000;

/// Silence between two notes played alone, in µs.
const APART: i64 = 1_500_000;

/// A tune and its bars.
#[derive(Clone)]
pub struct Tune {
    name: String,
    bars: Bars,
    notes: Vec<TrackNote>,
}

fn tune_note(key: u8, start: i64, end: i64) -> TrackNote {
    TrackNote::new(Pitch::Key(key), Micros(start), Micros(end - start))
}

/// Greensleeves, as the faults were heard in it.
fn greensleeves() -> Tune {
    let notes = [
        (64, 1.0),
        (67, 2.0),
        (69, 1.0),
        (71, 1.5),
        (72, 0.5),
        (71, 1.0),
        (69, 2.0),
        (66, 1.0),
        (62, 1.5),
        (64, 0.5),
        (66, 1.0),
        (67, 2.0),
        (64, 1.0),
        (64, 1.5),
        (63, 0.5),
        (64, 1.0),
        (66, 2.0),
        (63, 1.0),
        (59, 2.0),
        (64, 1.0),
        (67, 2.0),
        (69, 1.0),
        (71, 1.5),
        (72, 0.5),
        (71, 1.0),
        (69, 2.0),
        (66, 1.0),
        (62, 1.5),
        (64, 0.5),
        (66, 1.0),
        (67, 1.5),
        (66, 0.5),
        (64, 1.0),
        (63, 1.5),
        (61, 0.5),
        (63, 1.0),
        (64, 6.0),
    ];
    let mut at = 0;
    let notes = notes.map(|(key, eighths)| {
        let start = at;
        at += (eighths * 300_000.0) as i64;
        tune_note(key, start, at)
    });
    let bars = (0..9).map(|bar| Micros(300_000 + bar * 1_800_000));
    Tune {
        name: "Greensleeves".to_owned(),
        bars: Bars::new(bars.collect(), 2).division(3),
        notes: notes.to_vec(),
    }
}

/// Greensleeves and the folk tunes of the Public Domain Song Anthology (CC0) that the
/// chords are fitted to, as `tuning/chords/README.md` has them. Those from PDMX are
/// left out: nothing of chiff is to be set by them.
pub fn tunes() -> Result<Vec<Tune>, String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tuning/chords");
    let read = |ending: &str| {
        let path = folder.join(format!("sheets-train.{ending}"));
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let (names, songs) = (read("tsv")?, read("txt")?);
    let mut tunes = vec![greensleeves()];
    for (about, song) in names.lines().skip(1).zip(songs.trim().split("\n\n")) {
        let about: Vec<&str> = about.split('\t').collect();
        let [_, "folk", name, _, _, _, file] = about[..] else {
            continue;
        };
        if file.starts_with("psa/") {
            let tune = read_tune(name, song);
            tunes.push(tune.ok_or_else(|| format!("{name} cannot be read"))?);
        }
    }
    Ok(tunes)
}

fn read_tune(name: &str, song: &str) -> Option<Tune> {
    let mut lines = song.lines().map(|line| {
        let numbers = line.split_whitespace().map(|n| n.parse::<i64>().ok());
        numbers.collect::<Option<Vec<i64>>>()
    });
    let (head, starts, _chords) = (lines.next()??, lines.next()??, lines.next()??);
    let count = |i: usize| u8::try_from(*head.get(i)?).ok();
    let bars = Bars::new(starts.into_iter().map(Micros).collect(), count(0)?);
    let note = |line: Option<Vec<i64>>| match line?[..] {
        [start, end, key] => Some(tune_note(u8::try_from(key).ok()?, start, end)),
        _ => None,
    };
    Some(Tune {
        name: name.to_owned(),
        bars: bars.division(count(1)?),
        notes: lines.map(note).collect::<Option<_>>()?,
    })
}

/// Who plays the tunes.
#[derive(Clone)]
pub struct Player {
    name: &'static str,
    instrument: Instrument,
    /// Whether a bass and broken chords go under the tune.
    fingerstyle: bool,
    /// Whether other strings ring on into a note: then it is followed by its partials.
    rings: bool,
    /// Whether its expression plays high notes louder: then a note below both its
    /// neighbours is softer for a reason.
    highs: bool,
    /// What is allowed at most in the tests; none where the player shapes each note by
    /// those around it, with breath, tongue or voice, so that the note alone says little.
    #[cfg_attr(not(test), allow(dead_code))]
    limits: Option<Limits>,
}

/// How far a note may stick out at most, in dB, over the first 20 tunes. The
/// numbers in the comments are what was measured when the limits were set.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy)]
struct Limits {
    softer: f64,
    louder: f64,
    /// Softer or louder by an ornament.
    by_ornament: f64,
    weak_start: f64,
}

/// Every instrument that plays a tune but the organ, whose pipes know no louder or
/// softer, and the cello, which shapes a phrase with the bow: its notes alone swell and fade
/// as none does in a line.
fn players() -> Vec<Player> {
    let guitar = |kind| Instrument::Guitar(Guitar::default().kind(kind));
    let (nylon, steel) = (guitar(GuitarKind::Classical), guitar(GuitarKind::FlatTop));
    let plucked = |name, instrument, limits| Player {
        name,
        instrument,
        fingerstyle: false,
        rings: false,
        highs: false,
        limits: Some(limits),
    };
    let fingerstyle = |name, instrument, limits| Player {
        fingerstyle: true,
        rings: true,
        ..plucked(name, instrument, limits)
    };
    let shaped = |name, instrument| Player {
        name,
        instrument,
        fingerstyle: false,
        rings: false,
        highs: true,
        limits: None,
    };
    let limits = |softer, louder, by_ornament, weak_start| Limits {
        softer,
        louder,
        by_ornament,
        weak_start,
    };
    // Not measured: see `Heard::weak_start` and `stick_out`.
    let none = f64::INFINITY;
    vec![
        // Softer by 1.8, both guitars, on a long note that ends a phrase; without expression 0.8.
        // Louder by 1.1, by an ornament 2.9 and 2.7.
        plucked("nylon", nylon.clone(), limits(2.2, 1.4, 3.3, 1.3)),
        plucked("steel", steel.clone(), limits(2.2, 1.4, 3.1, 1.3)),
        // 2.7 and 3.5, steel 3.0 and 3.1, over an accompaniment.
        fingerstyle("nylon, fingerstyle", nylon, limits(3.1, none, 3.9, none)),
        fingerstyle("steel, fingerstyle", steel, limits(3.4, none, 3.5, none)),
        // 4.3, 1.2 and 4.6, over the strings that ring on.
        Player {
            rings: true,
            ..plucked(
                "harp",
                Instrument::Harp(Harp::default()),
                limits(4.7, 1.6, 5.1, none),
            )
        },
        // No key plays louder than another: 0.8, 0.7, 1.1 and 1.0.
        plucked(
            "harpsichord",
            Instrument::Harpsichord(Harpsichord::default()),
            limits(1.1, 1.1, 1.4, 1.3),
        ),
        // 1.4, 1.2, 1.1 and 2.0.
        Player {
            highs: true,
            ..plucked(
                "piano",
                Instrument::Piano(Piano::default()),
                limits(1.7, 1.5, 1.4, 2.3),
            )
        },
        shaped("flute", Instrument::Flute(Flute::default())),
        shaped("clarinet", Instrument::Clarinet(Clarinet::default())),
        shaped("voice", Instrument::Voice(Voice::new(Singer::female()))),
    ]
}

/// `tune` as `player` plays it.
fn arrange(tune: &Tune, player: &Player) -> Result<Track, String> {
    let events = tune.notes.iter().cloned().map(Event::Note).collect();
    let track = Track::new(player.instrument.clone(), Style::Melody, events).seed(1);
    let style = OrnamentStyle::usual(&player.instrument);
    let signs = ornaments(&track, &tune.bars, style, 1.0, None);
    let track = if player.fingerstyle {
        let key = track_key(&track, &tune.bars).map_err(|e| e.to_string())?;
        let key = key.ok_or("a tune without a key")?;
        let chords = track_chords(&track, &tune.bars, key).map_err(|e| e.to_string())?;
        fingerstyle(track, &tune.bars, &Harmony::new(key, chords)).map_err(|e| e.to_string())?
    } else {
        track
    };
    Ok(play_ornaments(
        improvise::expression(track, STRENGTH),
        &signs,
        None,
    ))
}

/// The samples of `track` from its first note's written start.
fn render(track: &Track) -> Result<Vec<f64>, String> {
    let render = || {
        let session = Session::new(RATE)?.with_data(chiff_organ::data());
        let mut timeline = Timeline::new(RATE)?.unlimited();
        timeline.add(Part::track(&session, track)?)?;
        while timeline.render_next(0)? {}
        let mut samples = vec![0.0; timeline.samples() as usize];
        timeline.mixer().fill(&mut samples);
        Ok(samples.split_off(timeline.lead_in() as usize))
    };
    let samples = render().map_err(|e: chiff::Error| e.to_string())?;
    Ok(samples.into_iter().map(f64::from).collect())
}

/// The samples from `from` on for `length`, both in µs.
fn cut(samples: &[f64], from: i64, length: i64) -> &[f64] {
    let at = |t: i64| ((t.max(0) * i64::from(RATE) / 1_000_000) as usize).min(samples.len());
    &samples[at(from)..at(from + length)]
}

/// The level in dB of the first [`PARTIALS`] of `key` in `samples`, which lets most of
/// what sounds on other keys pass.
fn partials(samples: &[f64], key: u8) -> f64 {
    let hz = 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2();
    let turn = std::f64::consts::TAU / samples.len().max(1) as f64;
    let of = |partial: u32| {
        let step = std::f64::consts::TAU * hz * f64::from(partial) / f64::from(RATE);
        let (mut re, mut im) = (0.0, 0.0);
        for (i, sample) in samples.iter().enumerate() {
            let window = 1.0 - (turn * i as f64).cos();
            let (sin, cos) = (step * i as f64).sin_cos();
            re += sample * window * cos;
            im += sample * window * sin;
        }
        re * re + im * im
    };
    db((1..=PARTIALS).map(of).sum::<f64>().sqrt() / samples.len().max(1) as f64)
}

/// A note of a tune as it was played.
#[derive(Debug, Clone)]
struct Heard {
    key: u8,
    start: i64,
    length: i64,
    /// How much louder it is than alone, in dB.
    level: f64,
    /// How much weaker its start is than the rest of it, against the note alone, in
    /// dB; none of a slurred one, or under an accompaniment.
    weak_start: Option<f64>,
    /// Whether it is the longest note of an ornament.
    ornament: bool,
    /// Whether a rest follows.
    rest: bool,
}

/// Each note of `tune` in `played`, which sounds as `sounds`: of an ornament the longest
/// note of its key.
fn hear(
    tune: &Tune,
    player: &Player,
    played: &Track,
    sounds: &[f64],
) -> Result<Vec<Heard>, String> {
    let note = |event: &Event| match event {
        Event::Note(note) => Some(note.clone()),
        _ => None,
    };
    let notes: Vec<TrackNote> = played.events.iter().filter_map(note).collect();
    let of = |written: &TrackNote| {
        let within = written.start.0..written.start.0 + written.length.0;
        let own = notes.iter().filter(|n| n.pitch == written.pitch);
        own.filter(|n| within.contains(&n.start.0))
            .max_by_key(|n| n.length)
    };
    let found: Vec<(usize, &TrackNote)> = (tune.notes.iter().enumerate())
        .filter_map(|(i, written)| Some((i, of(written)?)))
        .collect();

    // Each once, far apart: where it starts there.
    let mut alone = BTreeMap::new();
    let mut at = 0;
    for (_, note) in &found {
        let Pitch::Key(key) = note.pitch else {
            continue;
        };
        alone.entry((key, note.length.0)).or_insert_with(|| {
            at += note.length.0 + APART;
            at - note.length.0 - APART
        });
    }
    let events = alone
        .iter()
        .map(|(&(key, length), &start)| Event::Note(tune_note(key, start, start + length)));
    let mut events: Vec<Event> = events.collect();
    events.sort_by_key(|event| note(event).map(|n| n.start));
    let mut track = played.clone();
    track.events = events;
    let singly = render(&track)?;

    let heard = found.into_iter().filter_map(|(i, note)| {
        let Pitch::Key(key) = note.pitch else {
            return None;
        };
        let (start, length) = (note.start.0, note.length.0);
        let single = alone[&(key, length)];
        let body = length.min(BODY);
        let (here, there) = (cut(sounds, start, body), cut(&singly, single, body));
        let level = if player.rings {
            partials(here, key) - partials(there, key)
        } else {
            db(rms(here)) - db(rms(there))
        };
        let first = |samples, at| db(rms(cut(samples, at + START.0, START.1)));
        let alike = note.join == TrackNote::new(note.pitch, note.start, note.length).join;
        let end = tune.notes[i].start.0 + tune.notes[i].length.0;
        Some(Heard {
            key,
            start,
            length,
            level,
            weak_start: (alike && !player.rings)
                .then(|| level - (first(sounds, start) - first(&singly, single))),
            ornament: length < tune.notes[i].length.0 * 9 / 10,
            rest: (tune.notes.get(i + 1)).is_none_or(|next| next.start.0 - end >= REST),
        })
    });
    Ok(heard.collect())
}

/// How a note sticks out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    Softer,
    Louder,
    /// Where it or a neighbour has an ornament.
    SofterByOrnament,
    LouderByOrnament,
    WeakStart,
}

impl How {
    const ALL: [How; 5] = [
        How::Softer,
        How::Louder,
        How::SofterByOrnament,
        How::LouderByOrnament,
        How::WeakStart,
    ];

    fn name(self) -> &'static str {
        match self {
            How::Softer => "softer",
            How::Louder => "louder",
            How::SofterByOrnament => "softer, by an ornament",
            How::LouderByOrnament => "louder, by an ornament",
            How::WeakStart => "weak start",
        }
    }
}

/// How far each note of a tune sticks out in each way, in dB, where nothing excuses it.
fn stick_out<'a>(heard: &'a [Heard], player: &Player) -> Vec<(How, f64, &'a Heard)> {
    let mut out = Vec::new();
    for three in heard.windows(3) {
        let [before, note, after] = three else {
            continue;
        };
        // A note before a rest may fade, one after it start anew.
        if before.rest || note.rest {
            continue;
        }
        let (low, high) = (
            note.key < before.key.min(after.key),
            note.key > before.key.max(after.key),
        );
        let (softer, louder) = if three.iter().any(|n| n.ornament) {
            (How::SofterByOrnament, How::LouderByOrnament)
        } else {
            (How::Softer, How::Louder)
        };
        if !(player.highs && low) {
            out.push((softer, before.level.min(after.level) - note.level, note));
        }
        // Under an accompaniment its partials are also those of other notes.
        if !player.fingerstyle && !(player.highs && high) {
            out.push((louder, note.level - before.level.max(after.level), note));
        }
    }
    let starts = heard.iter();
    out.extend(starts.filter_map(|note| Some((How::WeakStart, note.weak_start?, note))));
    out
}

/// How a note sticks out, and by how many dB.
type Out = (How, f64, Heard);

/// `tune` played by `player`: the ways its notes stick out.
fn listen(tune: &Tune, player: &Player) -> Result<Vec<Out>, String> {
    let played = arrange(tune, player)?;
    let heard = hear(tune, player, &played, &render(&played)?)?;
    let out = stick_out(&heard, player).into_iter();
    Ok(out.map(|(how, by, note)| (how, by, note.clone())).collect())
}

/// What came of each player and tune, in order, worked out on every processor.
fn listen_to_all(tunes: &[Tune], players: &[Player]) -> Result<Vec<Vec<Out>>, String> {
    let jobs: Vec<(&Player, &Tune)> = (players.iter())
        .flat_map(|player| tunes.iter().map(move |tune| (player, tune)))
        .collect();
    let next = Mutex::new(0..jobs.len());
    let done = Mutex::new(BTreeMap::new());
    let work = || {
        loop {
            let Some(i) = next.lock().unwrap().next() else {
                return;
            };
            let result = listen(jobs[i].1, jobs[i].0);
            done.lock().unwrap().insert(i, result);
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(work);
        }
    });
    done.into_inner().unwrap().into_values().collect()
}

/// Plays the first `count` tunes on every instrument: how often a note sticks out, and
/// which.
pub fn report(count: usize) -> Result<String, String> {
    let (mut tunes, players) = (tunes()?, players());
    tunes.truncate(count);
    let all = listen_to_all(&tunes, &players)?;
    let mut table = format!(
        "{} tunes\n\n| Instrument | | Notes | By {HEARD_DB} dB | By 1.5 dB | Furthest |\n|---|---|---|---|---|---|\n",
        tunes.len()
    );
    let mut list = String::new();
    for (player, of_tunes) in players.iter().zip(all.chunks(tunes.len())) {
        for how in How::ALL {
            let mut found: Vec<(f64, &str, &Heard)> = (tunes.iter().zip(of_tunes))
                .flat_map(|(tune, notes)| notes.iter().map(|n| (tune.name.as_str(), n)))
                .filter(|(_, n)| n.0 == how)
                .map(|(tune, (_, by, note))| (*by, tune, note))
                .collect();
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
            let over = |db: f64| {
                let count = found.iter().filter(|n| n.0 >= db).count();
                format!(
                    "{count} ({:.1} %)",
                    100.0 * count as f64 / found.len().max(1) as f64
                )
            };
            if found.is_empty() {
                continue;
            }
            let furthest = found.first().map_or(0.0, |n| n.0);
            let _ = writeln!(
                table,
                "| {} | {} | {} | {} | {} | {furthest:.1} dB |",
                player.name,
                how.name(),
                found.len(),
                over(HEARD_DB),
                over(1.5)
            );
            for (by, tune, note) in found.iter().take_while(|n| n.0 >= HEARD_DB) {
                let _ = writeln!(
                    list,
                    "{}\t{}\t{by:.1} dB\t{tune}\t{:.2} s\tkey {}\t{} ms",
                    player.name,
                    how.name(),
                    note.start as f64 / 1e6,
                    note.key,
                    note.length / 1000
                );
            }
        }
    }
    Ok(format!("{table}\n{list}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A weak start that is known, held to what it is: the nylon guitar's G sharp above
    /// middle C after another note, 2.0 dB in the first 20 tunes, 5.0 in all.
    const KNOWN: (&str, u8, f64) = ("nylon", 68, 2.3);

    /// What in `out` is over the limits of `player`.
    fn over<'a>(out: &'a [Out], player: &Player) -> Vec<&'a Out> {
        let limits = player.limits.unwrap();
        let limit = |how, key| match how {
            How::Softer => limits.softer,
            How::Louder => limits.louder,
            How::SofterByOrnament | How::LouderByOrnament => limits.by_ornament,
            How::WeakStart if (player.name, key) == (KNOWN.0, KNOWN.1) => KNOWN.2,
            How::WeakStart => limits.weak_start,
        };
        out.iter()
            .filter(|(how, by, note)| *by > limit(*how, note.key))
            .collect()
    }

    #[test]
    fn plays_tunes_evenly() {
        let mut tunes = tunes().unwrap();
        tunes.truncate(20);
        let mut players = players();
        players.retain(|player| player.limits.is_some());
        let all = listen_to_all(&tunes, &players).unwrap();
        let mut faults = Vec::new();
        for (player, of_tunes) in players.iter().zip(all.chunks(tunes.len())) {
            for (tune, out) in tunes.iter().zip(of_tunes) {
                assert!(!out.is_empty(), "{}: nothing heard", tune.name);
                let over = over(out, player).into_iter();
                faults
                    .extend(over.map(|fault| format!("{}, {}: {fault:?}", player.name, tune.name)));
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// The faults there were, planted in Greensleeves as both guitars play it.
    #[test]
    fn hears_a_note_that_sticks_out() {
        let tune = greensleeves();
        type Plant = fn(&mut Track, usize);
        let plants: [(&str, Plant, How); 3] = [
            ("a note fades", |track, i| gain(track, i, -3.0), How::Softer),
            ("a note swells", |track, i| gain(track, i, 3.0), How::Louder),
            (
                "an ornament ends weakly",
                |track, i| gain(track, i, -10.0),
                How::SofterByOrnament,
            ),
        ];
        for player in players().iter().take(2) {
            let played = arrange(&tune, player).unwrap();
            let sounds = render(&played).unwrap();
            let heard = hear(&tune, player, &played, &sounds).unwrap();
            let owned = |heard: &[Heard]| -> Vec<Out> {
                let out = stick_out(heard, player).into_iter();
                out.map(|(how, by, note)| (how, by, note.clone())).collect()
            };
            assert!(over(&owned(&heard), player).is_empty());
            for (name, plant, how) in plants {
                let ornament = how == How::SofterByOrnament;
                let at = (2..heard.len() - 2)
                    .find(|&i| {
                        heard[i - 1..=i + 1].iter().any(|n| n.ornament) == ornament
                            && heard[i].ornament == ornament
                    })
                    .unwrap();
                let event = played.events.iter().position(|event| {
                    matches!(event, Event::Note(n) if n.start.0 == heard[at].start && n.pitch == Pitch::Key(heard[at].key))
                });
                let mut spoilt = played.clone();
                plant(&mut spoilt, event.unwrap());
                let heard = hear(&tune, player, &spoilt, &render(&spoilt).unwrap()).unwrap();
                let out = owned(&heard);
                assert!(
                    over(&out, player).iter().any(|o| o.0 == how),
                    "{}: {name}",
                    player.name
                );
            }
            // A string let go too early cancels the next one's start.
            let mut spoilt = sounds.clone();
            let from = (heard[9].start * i64::from(RATE) / 1_000_000) as usize;
            spoilt[from..from + RATE as usize * 18 / 1000]
                .iter_mut()
                .for_each(|s| *s *= 0.6);
            let out = owned(&hear(&tune, player, &played, &spoilt).unwrap());
            assert!(
                over(&out, player).iter().any(|o| o.0 == How::WeakStart),
                "{}: cancelled",
                player.name
            );
        }
    }

    fn gain(track: &mut Track, event: usize, db: f64) {
        if let Event::Note(note) = &mut track.events[event] {
            note.gain_db += db;
        }
    }
}
