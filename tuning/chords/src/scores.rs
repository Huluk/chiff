//! Lead sheets in MusicXML, a voice with chord symbols, read as [`crate::songs`]
//! has them.

use std::fmt::Write;

use crate::xml::{Node, parse};

/// A quarter note, in µs.
const QUARTER: f64 = 500_000.0;

/// The start of a note tied to the last one of the measure before.
const GOES_ON: f64 = -1.0;

/// A song as its block in the text file has it.
pub struct Sheet {
    pub text: String,
    pub mode: &'static str,
    pub metre: String,
    /// Bars, or halves of them, with a clear chord.
    pub clear: usize,
    /// The share of the time sung that is on a note of the clear chords.
    pub held: f64,
}

/// A note, or a chord symbol with its triad, 3 x root + kind, if it has one.
type Timed<T> = (f64, f64, T);

#[derive(Default)]
struct Measure {
    notes: Vec<Timed<i64>>,
    chords: Vec<(f64, Option<i64>)>,
    lasts: f64,
    ending: Option<String>,
}

/// Reads the voice with chord symbols of a score, as sung the last time through,
/// or says why it is of no use here.
pub fn read(text: &str) -> Result<Sheet, &'static str> {
    let score = parse(text).ok_or("no XML")?;
    let part = score
        .all("part")
        .find(|part| part.all("measure").any(|m| m.has("harmony")))
        .ok_or("no chords")?;
    let (measures, fifths, (beats, unit)) = measures(part)?;
    let full = beats as f64 * 4.0 / unit as f64;
    let (count, division) = match (beats, unit) {
        (6 | 9 | 12, 8) => (beats / 3, 3),
        (3, 8) => (1, 3),
        (2..=4, 4) => (beats, 2),
        (2, 2) => (4, 2),
        (3, 2) => (6, 2),
        _ => return Err("metre"),
    };
    let measures = last_time(measures);
    let (offsets, bars) = in_bars(&measures, full)?;
    let mut notes: Vec<Timed<i64>> = Vec::new();
    let mut chords: Vec<(f64, Option<i64>)> = Vec::new();
    for (measure, offset) in measures.iter().zip(&offsets) {
        for &(start, end, key) in &measure.notes {
            match notes.last_mut() {
                Some(last) if start == GOES_ON && last.2 == key && last.1 > offset - 1e-3 => {
                    last.1 = offset + end;
                }
                _ => notes.push((offset + start.max(0.0), offset + end, key)),
            }
        }
        chords.extend(
            measure
                .chords
                .iter()
                .map(|&(at, chord)| (offset + at, chord)),
        );
    }
    chords.sort_by(|a, b| a.0.total_cmp(&b.0));
    let last = *notes.last().ok_or("no notes")?;
    let under = chords.iter().rev().find(|chord| chord.0 < last.1 - 1e-3);
    let Some(&(_, Some(end))) = under else {
        return Err("no last chord");
    };
    let (tonic, mode) = key_of(fifths, end).ok_or("does not end on a tonic")?;
    if !holds(end, last.2) {
        return Err("does not end on the tonic chord");
    }

    let halves = if matches!((beats, unit), (4, 4) | (2, 2) | (6 | 12, 8)) {
        2
    } else {
        1
    };
    let place = full / f64::from(halves);
    let (mut clear, mut sung, mut held) = (0, 0.0, 0.0);
    let mut written = Vec::new();
    for i in 0..bars * halves as usize {
        let (start, end) = (i as f64 * place, (i + 1) as f64 * place);
        let chord = longest(&chords, start, end);
        written.push(chord.unwrap_or(-1).to_string());
        let Some(chord) = chord else { continue };
        let mut any = false;
        for &(from, to, key) in &notes {
            let time = to.min(end) - from.max(start);
            if time > 1e-6 {
                any = true;
                sung += time;
                held += if holds(chord, key) { time } else { 0.0 };
            }
        }
        clear += usize::from(any);
    }

    let time = |quarters: f64| (quarters * QUARTER).round() as i64;
    let starts: Vec<String> = (0..=bars)
        .map(|i| time(i as f64 * full).to_string())
        .collect();
    let mut text = format!(
        "{count} {division} {tonic}\n{}\n{}\n",
        starts.join(" "),
        written.join(" ")
    );
    for (start, end, key) in notes {
        let _ = writeln!(text, "{} {} {key}", time(start), time(end));
    }
    Ok(Sheet {
        text,
        mode,
        metre: format!("{beats}/{unit}"),
        clear,
        held: held / f64::max(sung, 1e-6),
    })
}

/// The measures of `part`, its one key signature and its one time signature.
#[allow(clippy::type_complexity)]
fn measures(part: &Node) -> Result<(Vec<Measure>, i64, (i64, i64)), &'static str> {
    let (mut fifths, mut metre, mut divisions) = (None, None, 1.0);
    let mut voice: Option<String> = None;
    let mut ending: Option<String> = None;
    let mut tied: Option<i64> = None;
    let mut measures: Vec<Measure> = Vec::new();
    for measure in part.all("measure") {
        let mut found = Measure::default();
        let (mut at, mut start) = (0.0_f64, 0.0_f64);
        for node in &measure.children {
            let lasts = node.number("duration").unwrap_or(0.0) / divisions;
            match node.name.as_str() {
                "attributes" => {
                    divisions = node.number("divisions").unwrap_or(divisions);
                    let new = node.number("key/fifths").map(|x| x as i64);
                    if new.is_some() && fifths.is_some() && new != fifths {
                        return Err("changes key");
                    }
                    fifths = new.or(fifths);
                    let new = node.number("time/beats").zip(node.number("time/beat-type"));
                    let new = new.map(|(beats, unit)| (beats as i64, unit as i64));
                    if new.is_some() && metre.is_some() && new != metre {
                        return Err("changes metre");
                    }
                    metre = new.or(metre);
                }
                "backup" => at -= lasts,
                "forward" => {
                    at += lasts;
                    found.lasts = found.lasts.max(at);
                }
                "harmony" => {
                    let offset = node.number("offset").unwrap_or(0.0) / divisions;
                    found.chords.push((at + offset, triad(node)));
                }
                "barline" => {
                    for end in node.all("ending") {
                        if end.attribute("type") == Some("start") {
                            ending = end.attribute("number").map(str::to_owned);
                        }
                    }
                    found.ending = found.ending.take().or(ending.clone());
                    let stops =
                        |e: &Node| matches!(e.attribute("type"), Some("stop" | "discontinue"));
                    if node.all("ending").any(stops) {
                        ending = None;
                    }
                }
                "sound" | "direction" => {
                    let sound = if node.name == "sound" {
                        Some(node)
                    } else {
                        node.child("sound")
                    };
                    let jumps = ["dacapo", "dalsegno", "fine", "tocoda"];
                    if sound.is_some_and(|s| jumps.iter().any(|jump| s.attribute(jump).is_some())) {
                        return Err("jumps");
                    }
                }
                "note" if !node.has("grace") => {
                    if node.has("chord") {
                        at = start;
                    }
                    start = at;
                    at += lasts;
                    found.lasts = found.lasts.max(at);
                    let staff = node.at("staff").unwrap_or("1");
                    let (Some(pitch), "1", false) = (node.child("pitch"), staff, node.has("cue"))
                    else {
                        continue;
                    };
                    let of = node.at("voice").unwrap_or("1");
                    if voice.get_or_insert(of.to_owned()) != of {
                        continue;
                    }
                    let key = key(pitch).ok_or("pitch")?;
                    let stops = node
                        .all("tie")
                        .any(|tie| tie.attribute("type") == Some("stop"));
                    let starts = node
                        .all("tie")
                        .any(|tie| tie.attribute("type") == Some("start"));
                    match found.notes.last_mut() {
                        Some(last) if node.has("chord") && last.0 == start => {
                            last.2 = last.2.max(key);
                        }
                        Some(last) if stops && last.2 == key && last.1 == start => last.1 = at,
                        None if stops && tied == Some(key) && start == 0.0 => {
                            found.notes.push((GOES_ON, at, key));
                        }
                        _ => found.notes.push((start, at, key)),
                    }
                    tied = starts.then_some(key);
                }
                _ => {}
            }
        }
        found.ending = found.ending.or(ending.clone());
        measures.push(found);
    }
    let (fifths, metre) = (fifths.unwrap_or(0), metre.ok_or("no metre")?);
    Ok((measures, fifths, metre))
}

/// Leaves out each ending another one follows at once.
fn last_time(measures: Vec<Measure>) -> Vec<Measure> {
    let endings: Vec<Option<String>> = measures.iter().map(|m| m.ending.clone()).collect();
    let is_left_out = |i: usize| {
        endings[i].is_some() && {
            let next = endings[i..].iter().find(|ending| **ending != endings[i]);
            next.is_some_and(Option::is_some)
        }
    };
    let mut kept: Vec<Measure> = Vec::new();
    for (i, measure) in measures.into_iter().enumerate() {
        if !is_left_out(i) && measure.lasts > 0.0 {
            kept.push(measure);
        }
    }
    kept
}

/// Where each measure starts, in quarter notes from the start of a full first
/// bar, and how many bars there are; parts of a bar around a repeat are one bar.
fn in_bars(measures: &[Measure], full: f64) -> Result<(Vec<f64>, usize), &'static str> {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let mut offsets = Vec::new();
    let mut at = 0.0;
    for (i, measure) in measures.iter().enumerate() {
        let within = at % full;
        let starts_bar = near(within, 0.0) || near(within, full);
        if i == 0 && measure.lasts < full - 1e-3 {
            at = full - measure.lasts;
        } else if !starts_bar && !near(within + measure.lasts, full) {
            return Err("uneven bars");
        }
        if measure.lasts > full + 1e-3 {
            return Err("uneven bars");
        }
        offsets.push(at);
        at += measure.lasts;
    }
    Ok((offsets, (at / full - 1e-3).ceil() as usize))
}

/// The tonic and the mode of a song with `fifths` sharps that ends on `chord`.
fn key_of(fifths: i64, chord: i64) -> Option<(i64, &'static str)> {
    let major = (fifths * 7).rem_euclid(12);
    match ((chord / 3 - major).rem_euclid(12), chord % 3) {
        (0, 0) => Some((major, "major")),
        (9, 1) => Some(((major + 9) % 12, "minor")),
        (2, 1) => Some(((major + 2) % 12, "dorian")),
        (7, 0) => Some(((major + 7) % 12, "mixolydian")),
        _ => None,
    }
}

fn step(name: &str) -> Option<i64> {
    let at = "C D EF G A B".find(name)?;
    (name.len() == 1 && name != " ").then_some(at as i64)
}

fn key(pitch: &Node) -> Option<i64> {
    let alter = pitch.number("alter").unwrap_or(0.0) as i64;
    let octave = pitch.number("octave")? as i64;
    Some(12 * (octave + 1) + step(pitch.at("step")?)? + alter)
}

fn triad(harmony: &Node) -> Option<i64> {
    let alter = harmony.number("root/root-alter").unwrap_or(0.0) as i64;
    let root = (step(harmony.at("root/root-step")?)? + alter).rem_euclid(12);
    let kind = harmony.at("kind")?;
    let kind = match kind {
        _ if kind.starts_with("minor") || kind == "major-minor" => 1,
        "diminished" | "diminished-seventh" | "half-diminished" => 2,
        _ if kind.starts_with("major") || kind.starts_with("dominant") => 0,
        _ => return None,
    };
    Some(3 * root + kind)
}

fn holds(chord: i64, key: i64) -> bool {
    let above = (key - chord / 3).rem_euclid(12);
    [[0, 4, 7], [0, 3, 7], [0, 3, 6]][(chord % 3) as usize].contains(&above)
}

/// The chord that lasts more than half of the time from `start` to `end`.
fn longest(chords: &[(f64, Option<i64>)], start: f64, end: f64) -> Option<i64> {
    let mut lasting: Vec<(i64, f64)> = Vec::new();
    for (i, &(from, chord)) in chords.iter().enumerate() {
        let to = chords.get(i + 1).map_or(f64::INFINITY, |next| next.0);
        let lasts = to.min(end) - from.max(start);
        let Some(chord) = chord.filter(|_| lasts > 0.0) else {
            continue;
        };
        match lasting.iter_mut().find(|l| l.0 == chord) {
            Some(l) => l.1 += lasts,
            None => lasting.push((chord, lasts)),
        }
    }
    let most = lasting.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (most.1 > (end - start) / 2.0 + 1e-6).then_some(most.0)
}
