//! `chiff-tune verify`: chiff's sounds checked note by note, ported from
//! Tontreffer's `make verify` and widened for the voices.
//!
//! - [`hearing`]: how a pitch detector hears a sound;
//! - [`loudness`]: loudness over good speakers and through a phone's;
//! - [`note`]: what is measured of a sound, and what fails of it;
//! - [`subjects`]: the sounds checked.

pub mod hearing;
pub mod loudness;
pub mod note;
pub mod subjects;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use chiff::{
    Event, Instrument, Micros, Note, Pitch, PlainTone, Renderer, Session, Sound, Style, Track,
    TrackNote,
};

use crate::{Error, Result, fail, io_at};
use note::{Limits, Listening, Measured, level_problems, levels, pitch_problem};
use subjects::{EASES_OFF, Group, LINE_NOTE, Line, NAMES, Neighbours, SUNG};

/// How to call the command.
pub const USAGE: &str =
    "       chiff-tune verify [NAME ...] [--step SEMITONES (1)] [--personas N (8)]
           [--limit TIMES (12)] [--cap MS (45)] [--tsv FILE]
  NAME: plain, piano, harp, pizzicato, harpsichord, guitar, flute, clarinet,
    long, male, female, types, personas, takes, blends, tunings, or voices for
    the last seven; all by default. Run it with --release: it times the sounds.
    Exits with 1 if any sound fails";

/// The rate the sounds are rendered at, in Hz.
const RATE: u32 = 48_000;

/// What the sounds may measure, Tontreffer's limits.
pub const LIMITS: Limits = Limits {
    loudness: 0.5,
    softer: 0.5,
    times: 12.0,
    cap_ms: 45.0,
    gross: 0.02,
    cents: 3.0,
    fundamental_db: 20.0,
    brightness_step: 25.0,
    fundamental_step: 8.0,
};

/// What to check, and how closely.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    names: Vec<String>,
    /// Semitones from one checked note to the next.
    pub step: u8,
    /// How many personas of each voice type, and takes of each singer.
    pub personas: u64,
    limits: Limits,
    tsv: Option<PathBuf>,
}

fn parse(args: &[&str]) -> Result<Settings> {
    let mut settings = Settings {
        names: Vec::new(),
        step: 1,
        personas: 8,
        limits: LIMITS,
        tsv: None,
    };
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        if !arg.starts_with('-') {
            match arg {
                "voices" => settings
                    .names
                    .extend(NAMES[9..].iter().map(|n| n.to_string())),
                _ if NAMES.contains(&arg) => settings.names.push(arg.to_string()),
                _ => return fail(format!("unknown sound {arg}")),
            }
            continue;
        }
        let value = *args
            .next()
            .ok_or_else(|| Error::new(format!("{arg}: wants a value")))?;
        let bad = || Error::new(format!("{arg} {value}: want a number above 0"));
        let number = || {
            value
                .parse()
                .ok()
                .filter(|v: &f64| *v > 0.0)
                .ok_or_else(bad)
        };
        match arg {
            "--step" => {
                settings.step = value
                    .parse()
                    .ok()
                    .filter(|s| (1..=12).contains(s))
                    .ok_or_else(bad)?
            }
            "--personas" => settings.personas = value.parse().map_err(|_| bad())?,
            "--limit" => settings.limits.times = number()?,
            "--cap" => settings.limits.cap_ms = number()?,
            "--tsv" => settings.tsv = Some(PathBuf::from(value)),
            _ => return fail(format!("unknown option {arg}")),
        }
    }
    if settings.names.is_empty() {
        settings.names = NAMES.map(String::from).to_vec();
    }
    Ok(settings)
}

/// `midi` as a note name, such as F#4.
fn note_name(midi: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(midi % 12)],
        i16::from(midi / 12) - 1
    )
}

fn render(renderer: &mut Renderer, sound: &Sound) -> Result<Vec<f32>> {
    let rendered = renderer.render(sound);
    Ok(rendered.map_err(|e| Error::new(e.to_string()))?.samples)
}

fn measure(renderer: &mut Renderer, group: &Group, key: u8) -> Result<Measured> {
    measure_at(renderer, group, group.hz(key))
}

fn measure_at(renderer: &mut Renderer, group: &Group, hz: f64) -> Result<Measured> {
    let listening = group.listening;
    let mut play = |instrument: &Instrument| {
        let note = Note::new(instrument.clone(), hz, group.length)
            .seed(group.seed)
            .pedal(group.pedal);
        render(renderer, &Sound::Note(note))
    };
    let sound = play(&group.instrument)?;
    if group.steady == group.instrument {
        return Ok(Measured::of(&sound, &sound, RATE, hz, listening));
    }
    let steady = play(&group.steady)?;
    Ok(Measured::of(&sound, &steady, RATE, hz, listening))
}

/// What jumps between `low` and `high`, notes of `group` a semitone apart
/// from `key`.
fn jumps(
    renderer: &mut Renderer,
    group: &Group,
    key: u8,
    low: &Measured,
    high: &Measured,
    limits: &Limits,
) -> Result<Vec<String>> {
    let jumps = low.jumps(high, limits);
    match group.neighbours {
        Neighbours::Apart => return Ok(Vec::new()),
        Neighbours::Crossing if !jumps.is_empty() => {}
        _ => return Ok(jumps),
    }
    let mut jumps = Vec::new();
    let mut before = low.clone();
    for quarter in 1..=4 {
        let hz = group.hz(key) * 2f64.powf(f64::from(quarter) / 48.0);
        let next = measure_at(renderer, group, hz)?;
        let found = before.jumps(&next, limits);
        jumps.extend(found.iter().map(|j| format!("{j} within a quarter")));
        before = next;
    }
    Ok(jumps)
}

/// How long a note of `group` takes: in ms, and in times the plain tone at
/// C4, each the fastest of three taken in turns.
fn timed(renderer: &mut Renderer, group: &Group, key: u8) -> Result<(f64, f64)> {
    let note = Note::new(group.instrument.clone(), group.hz(key), group.length);
    let note = Sound::Note(note.pedal(group.pedal));
    let plain = Instrument::PlainTone(PlainTone::default());
    let plain = Sound::Note(Note::new(plain, 261.625_565_300_598_6, group.length));
    let (mut own, mut base) = (f64::INFINITY, f64::INFINITY);
    for round in 0..4 {
        for (sound, fastest) in [(&note, &mut own), (&plain, &mut base)] {
            let start = Instant::now();
            render(renderer, sound)?;
            if round > 0 {
                *fastest = fastest.min(1000.0 * start.elapsed().as_secs_f64());
            }
        }
    }
    Ok((own, own / base))
}

/// `work` for each of `0..count` on half the machine's cores.
fn shared<T: Send>(
    count: usize,
    work: impl Fn(&mut Renderer, usize) -> T + Sync,
) -> Result<Vec<T>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
    let next = AtomicUsize::new(0);
    let renderer = Renderer::new(RATE).map_err(|e| Error::new(e.to_string()))?;
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                let mut renderer = renderer.clone();
                let (next, work) = (&next, &work);
                scope.spawn(move || {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= count {
                            return done;
                        }
                        done.push((i, work(&mut renderer, i)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a check panicked"))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    Ok(done.into_iter().map(|(_, result)| result).collect())
}

/// A group's notes as measured, and its slowest: ms, times the plain tone
/// and which.
struct Checked {
    notes: Vec<(u8, Measured)>,
    slowest: Option<(f64, f64, u8)>,
    problems: Vec<String>,
}

fn check(group: &Group, results: Vec<Result<Measured>>, settings: &Settings) -> Result<Checked> {
    let limits = &Limits {
        loudness: settings.limits.loudness + group.louder,
        softer: settings.limits.softer + group.softer.max(group.louder),
        cents: settings.limits.cents + group.scatter,
        fundamental_db: settings.limits.fundamental_db + group.weaker,
        ..settings.limits
    };
    let mut problems = Vec::new();
    let mut renderer = Renderer::new(RATE).map_err(|e| Error::new(e.to_string()))?;
    let mut notes: Vec<(u8, Measured)> = Vec::new();
    for (&key, result) in group.keys.iter().zip(results) {
        match result {
            Err(e) => problems.push(format!("{} {e}", note_name(key))),
            Ok(measured) => {
                let failed = measured.problems(limits);
                problems.extend(failed.iter().map(|p| format!("{} {p}", note_name(key))));
                notes.push((key, measured));
            }
        }
    }
    for pair in notes.windows(2) {
        let [(low, a), (high, b)] = pair else {
            continue;
        };
        if high - low == 1 {
            let jumps = jumps(&mut renderer, group, *low, a, b, limits)?;
            let at = format!("{}–{}", note_name(*low), note_name(*high));
            problems.extend(jumps.iter().map(|jump| format!("{at} {jump}")));
        }
    }
    let mut slowest: Option<(f64, f64, u8)> = None;
    if group.timed {
        for (key, _) in &notes {
            let (ms, times) = timed(&mut renderer, group, *key)?;
            if ms > limits.cap_ms || times > limits.times {
                let name = note_name(*key);
                problems.push(format!(
                    "{name} took {ms:.1} ms, {times:.1} times the plain tone"
                ));
            }
            if slowest.is_none_or(|(_, most, _)| times > most) {
                slowest = Some((ms, times, *key));
            }
        }
    }
    Ok(Checked {
        notes,
        slowest,
        problems,
    })
}

/// The note where `of` is highest.
fn most(notes: &[(u8, Measured)], of: impl Fn(&Measured) -> f64) -> (f64, String) {
    notes.iter().map(|(key, m)| (of(m), note_name(*key))).fold(
        (f64::NEG_INFINITY, String::new()),
        |a, b| {
            if b.0 > a.0 { b } else { a }
        },
    )
}

fn summary(group: &Group, checked: &Checked) -> String {
    let notes = &checked.notes;
    let mut out = format!("{}, {} notes", group.name, notes.len());
    if notes.is_empty() {
        return out;
    }
    let quiet = most(notes, |m| -m.loudness.good);
    let loud = most(notes, |m| m.loudness.good);
    let peak = most(notes, |m| m.peak_db);
    let gross = most(notes, |m| m.heard.gross);
    let off = most(notes, |m| m.heard.cents.abs());
    let weak = most(notes, |m| -m.fundamental_db);
    let phone = most(notes, |m| -m.loudness.phone);
    let _ = write!(
        out,
        "\n  loudness {:.1} to {:.1} LUFS, peak ≤ {:.1} dBFS",
        -quiet.0, loud.0, peak.0
    );
    if let Some((ms, times, key)) = checked.slowest {
        let _ = write!(
            out,
            ", slowest {times:.1} times the plain tone, {ms:.1} ms ({})",
            note_name(key)
        );
    }
    let _ = write!(
        out,
        "\n  pitch: ≤ {:.0} % of frames off ({}), the rest ≤ {:.1} cents ({})",
        100.0 * gross.0,
        gross.1,
        off.0,
        off.1
    );
    let step = notes
        .windows(2)
        .filter(|pair| group.neighbours != Neighbours::Apart && pair[1].0 - pair[0].0 == 1)
        .map(|pair| (pair[0].1.brightening(&pair[1].1), pair[0].0))
        .fold(
            (0.0, 0),
            |a: (f64, u8), b| if b.0.abs() > a.0.abs() { b } else { a },
        );
    let _ = write!(out, "\n  fundamental ≥ {:.0} dB ({})", -weak.0, weak.1);
    if step.1 > 0 {
        let (low, high) = (note_name(step.1), note_name(step.1 + 1));
        let _ = write!(
            out,
            ", largest brightness step {:+.0} % ({low}–{high})",
            step.0
        );
    }
    let _ = write!(
        out,
        "\n  through a phone ≥ {:.1} LUFS ({})",
        -phone.0, phone.1
    );
    out
}

/// `line` rendered and checked: how it sounds and what fails.
fn check_line(line: &Line, limits: &Limits) -> Result<(String, Vec<String>)> {
    let hz = |key: u8| 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    let note = |(i, &(key, vowel)): (usize, &(u8, Option<chiff::Vowel>))| {
        let start = Micros(i as i64 * LINE_NOTE.0);
        let eases_off = match line.instrument {
            Instrument::Voice(_) if i + 1 == line.notes.len() => EASES_OFF.0,
            _ => 0,
        };
        let note = TrackNote::new(Pitch::Key(key), start, Micros(LINE_NOTE.0 + eases_off));
        Event::Note(match vowel {
            Some(vowel) => note.phone(vowel),
            None => note,
        })
    };
    let events = line.notes.iter().enumerate().map(note).collect();
    let track = Track::new(line.instrument.clone(), Style::Melody, events);
    let played = Session::new(RATE)
        .and_then(|session| session.render(&track))
        .map_err(|e| Error::new(e.to_string()))?;
    let x = &played.samples;
    let (loudness, peak_db, edges) = levels(x, RATE);
    let mut problems = level_problems(&loudness, peak_db, &edges, limits);
    // The first note begins before the line's 0.
    let samples = |us: i64| played.lead_in + (us * i64::from(RATE) / 1_000_000) as usize;
    let (mut gross, mut cents) = (0.0f64, 0.0f64);
    for (i, &(key, _)) in line.notes.iter().enumerate() {
        let start = i as i64 * LINE_NOTE.0;
        let from = samples(if i == 0 { 0 } else { start + 80_000 });
        let to = samples(start + LINE_NOTE.0 - 100_000).min(x.len());
        let note = &x[from.min(to)..to];
        let listening = match line.instrument {
            Instrument::Voice(_) if i == 0 => SUNG,
            _ => Listening::default(),
        };
        let heard = listening.hears(note, RATE, hz(key));
        gross = gross.max(heard.gross);
        cents = cents.max(heard.cents.abs());
        problems.extend(
            pitch_problem(&heard, limits)
                .map(|p| format!("note {} ({}) {p}", i + 1, note_name(key))),
        );
    }
    let names: Vec<String> = line.notes.iter().map(|&(key, _)| note_name(key)).collect();
    let summary = format!(
        "{} {}\n  {:.1} LUFS, peak {peak_db:.1} dBFS, ≤ {:.0} % of frames off, \
         the rest ≤ {cents:.1} cents",
        line.name,
        names.join(" "),
        loudness.good,
        100.0 * gross
    );
    Ok((summary, problems))
}

/// Checks what `args` name and prints it; whether all passed.
pub fn run(args: &[&str]) -> Result<bool> {
    let settings = parse(args)?;
    let mut table = String::from(
        "sound\tkey\ta4\tseed\tlufs\tpeak_db\tgross\tcents\tfundamental_db\tbrightness\tphone_lufs\n",
    );
    let (mut checks, mut failures) = (0, 0);
    let mut report = |summary: String, problems: &[String]| {
        println!("{summary}");
        for problem in problems {
            println!("  FAIL {problem}");
        }
        failures += problems.len();
    };
    for name in &settings.names {
        let groups = subjects::groups(name, &settings);
        let notes: Vec<(&Group, u8)> = groups
            .iter()
            .flat_map(|group| group.keys.iter().map(move |&key| (group, key)))
            .collect();
        checks += notes.len();
        let mut results = shared(notes.len(), |renderer, i| {
            let (group, key) = notes[i];
            measure(renderer, group, key)
        })?
        .into_iter();
        for group in &groups {
            let results = results.by_ref().take(group.keys.len()).collect();
            let checked = check(group, results, &settings)?;
            for (key, m) in &checked.notes {
                let _ = writeln!(
                    table,
                    "{}\t{key}\t{}\t{}\t{:.2}\t{:.2}\t{:.4}\t{:.2}\t{:.2}\t{:.3}\t{:.2}",
                    group.name,
                    group.a4,
                    group.seed,
                    m.loudness.good,
                    m.peak_db,
                    m.heard.gross,
                    m.heard.cents,
                    m.fundamental_db,
                    m.brightness,
                    m.loudness.phone
                );
            }
            report(summary(group, &checked), &checked.problems);
        }
        for line in subjects::lines(name) {
            checks += 1;
            let (summary, problems) = check_line(&line, &settings.limits)?;
            report(summary, &problems);
        }
    }
    if let Some(path) = &settings.tsv {
        std::fs::write(path, table).map_err(io_at(path))?;
    }
    println!("{checks} sounds checked, {failures} failures");
    Ok(failures == 0)
}
