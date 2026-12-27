//! The tune and the alto of each prelude, read from its MIDI file and kept as text.

use std::fmt::Write;
use std::path::Path;

use chiff_midi::MidiFile;
use chiff_tune::cache::sha256_bytes;
use chiff_tune::{Error, Result};

/// Parts of a beat, a quarter note, that times are counted in.
pub const BEAT: i64 = 48;

/// A note, its times in parts of a beat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Note {
    pub start: i64,
    pub end: i64,
    pub key: i64,
}

/// A prelude, the notes of each voice in order.
#[derive(Default)]
pub struct Prelude {
    pub tune: Vec<Note>,
    pub alto: Vec<Note>,
    pub bass: Vec<Note>,
}

fn failed(path: &Path, e: impl std::fmt::Display) -> Error {
    Error::new(format!("{}: {e}", path.display()))
}

/// Reads the preludes of `dir/preludes.tsv` from the files `BWV.mid` in `scores`, and
/// writes `dir/preludes.txt`.
pub fn read(dir: &Path, scores: &Path) -> Result<()> {
    let list = dir.join("preludes.tsv");
    let about = std::fs::read_to_string(&list).map_err(|e| failed(&list, e))?;
    let mut text = String::new();
    for line in about.lines().skip(1) {
        let columns: Vec<&str> = line.split('\t').collect();
        let [bwv, .., sha256, alto] = columns[..] else {
            return Err(failed(&list, format!("too few columns: {line}")));
        };
        let file = scores.join(format!("{bwv}.mid"));
        let bytes = std::fs::read(&file).map_err(|e| failed(&file, e))?;
        if sha256_bytes(&bytes) != sha256 {
            return Err(failed(&file, "not the file of the list"));
        }
        let midi = chiff_midi::read(&bytes).map_err(|e| failed(&file, e))?;
        let voices = voices(&midi, alto == "part");
        let _ = writeln!(text, "{bwv}");
        for (name, notes) in ["tune", "alto", "bass"].iter().zip(voices) {
            for note in notes {
                let _ = writeln!(text, "{name} {} {} {}", note.start, note.end, note.key);
            }
        }
        text.push('\n');
    }
    let to = dir.join("preludes.txt");
    std::fs::write(&to, text).map_err(|e| failed(&to, e))
}

/// The tune, the alto and the bass. The tune is the first part, and the alto the third
/// where it `has_part`, as the second doubles the first; else the first is a staff
/// with both. The bass is the last part.
fn voices(midi: &MidiFile, has_part: bool) -> [Vec<Note>; 3] {
    let parts: Vec<Vec<Note>> = midi
        .parts
        .iter()
        .map(|part| {
            let at = |micros: i64| beat(midi, micros);
            let notes = part.notes.iter().map(|note| Note {
                start: at(note.start.0),
                end: at(note.start.0 + note.length.0),
                key: note.key.into(),
            });
            let mut notes: Vec<Note> = notes.collect();
            notes.sort_unstable();
            notes.dedup();
            notes
        })
        .collect();
    let bass = parts.last().cloned().unwrap_or_default();
    let first = parts.first().cloned().unwrap_or_default();
    if has_part {
        return [first, parts.get(2).cloned().unwrap_or_default(), bass];
    }
    let is_under = |note: &Note| {
        let at = (note.start + BEAT / 16).min((note.start + note.end) / 2);
        first
            .iter()
            .any(|n| n.key > note.key && n.start <= at && at < n.end)
    };
    let (alto, tune) = first.iter().partition(|note| is_under(note));
    [tune, alto, bass]
}

/// `micros` in parts of a beat; all the preludes are in 4/4.
fn beat(midi: &MidiFile, micros: i64) -> i64 {
    let bar = midi
        .bars
        .partition_point(|at| at.0 <= micros)
        .clamp(1, midi.bars.len() - 1)
        - 1;
    let (from, to) = (midi.bars[bar].0, midi.bars[bar + 1].0);
    let share = (micros - from) as f64 / (to - from) as f64;
    bar as i64 * 4 * BEAT + (share * (4 * BEAT) as f64).round() as i64
}

/// The preludes of `dir/preludes.txt`.
pub fn load(dir: &Path) -> Result<Vec<Prelude>> {
    let path = dir.join("preludes.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| failed(&path, e))?;
    let mut preludes: Vec<Prelude> = Vec::new();
    for block in text.split("\n\n").filter(|block| !block.trim().is_empty()) {
        let mut prelude = Prelude::default();
        // The first line is its number.
        for line in block.lines().skip(1) {
            let mut words = line.split(' ');
            let voice = words.next();
            let numbers: Vec<i64> = words.filter_map(|word| word.parse().ok()).collect();
            let [start, end, key] = numbers[..] else {
                return Err(failed(&path, format!("not a note: {line}")));
            };
            let to = match voice {
                Some("tune") => &mut prelude.tune,
                Some("alto") => &mut prelude.alto,
                Some("bass") => &mut prelude.bass,
                _ => return Err(failed(&path, format!("not a voice: {line}"))),
            };
            to.push(Note { start, end, key });
        }
        preludes.push(prelude);
    }
    Ok(preludes)
}
