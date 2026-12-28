//! Reads a recipe's `melodies.txt`: single lines of LilyPond's notation with their signs,
//! as `tuning/organ-solo` and `tuning/harpsichord-ornaments` have them.
//!
//! Each starts with lines of a word and what it says, of which `title` is the first;
//! `beat`, `bar` and `upbeat` are lengths. Pitches are relative to the key `from`, as with
//! `\relative`, or absolute without it.

use crate::{Error, Result};

/// The shortest unit all lengths are whole numbers of: a 384th note.
pub const WHOLE: i64 = 384;

/// A note, or a rest where `key` is none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// Its MIDI key.
    pub key: Option<u8>,
    /// When it starts, from the start of the piece.
    pub start: i64,
    /// How long it lasts, with those tied to it.
    pub length: i64,
    pub sign: Option<Sign>,
    /// The key of the small note before it.
    pub small: Option<u8>,
}

/// The ornament on a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// A trill, long or short.
    Trill,
    /// A mordent, with or without a small note before it.
    Mordent,
    /// A turn.
    Turn,
    /// A small note before the note, and no other sign.
    Lean,
}

/// A line of music.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Of what it is.
    pub title: String,
    /// Which hand plays it: `true` for the lower.
    pub lower: bool,
    /// How long a beat is.
    pub beat: i64,
    /// How long a bar is, 0 where the file does not say.
    pub bar: i64,
    /// What comes before the first bar line.
    pub upbeat: i64,
    /// Beats in a minute, 0 where the file does not say.
    pub tempo: u32,
    /// Its notes and rests, one after another.
    pub notes: Vec<Note>,
}

/// The pieces of a file.
pub fn read(text: &str) -> Result<Vec<Piece>> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut from = None;
    let mut music = String::new();
    let finish = |pieces: &mut Vec<Piece>, music: &mut String, from| -> Result<()> {
        if let Some(piece) = pieces.last_mut() {
            piece.notes =
                notes(music, from).map_err(|e| Error::new(format!("{}: {e}", piece.title)))?;
        }
        music.clear();
        Ok(())
    };
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let (word, says) = line.split_once(' ').unwrap_or((line, ""));
        if word == "title" {
            finish(&mut pieces, &mut music, from)?;
            from = None;
            pieces.push(Piece {
                title: says.to_owned(),
                lower: false,
                beat: 0,
                bar: 0,
                upbeat: 0,
                tempo: 0,
                notes: Vec::new(),
            });
            continue;
        }
        let Some(piece) = pieces.last_mut() else {
            if line.is_empty() {
                continue;
            }
            return Err(Error::new("no title"));
        };
        let number = |says: &str| {
            let number = says.split(' ').next().unwrap_or_default().parse::<u32>();
            number.map_err(|_| Error::new(format!("no number: {line}")))
        };
        match word {
            "typeset" | "url" | "file" | "sha256" => {}
            "hand" => piece.lower = says == "lower",
            "beat" => piece.beat = fraction(says)?,
            "bar" => piece.bar = fraction(says)?,
            "upbeat" => piece.upbeat = fraction(says)?,
            "tempo" => piece.tempo = number(says)?,
            "from" => from = Some(number(says)? as i32),
            _ => {
                music.push_str(line);
                music.push(' ');
            }
        }
    }
    finish(&mut pieces, &mut music, from)?;
    Ok(pieces)
}

fn fraction(text: &str) -> Result<i64> {
    let parts = text
        .split_once('/')
        .map(|(a, b)| (a.parse::<i64>(), b.parse::<i64>()));
    match parts {
        Some((Ok(a), Ok(b))) if b > 0 && WHOLE % b == 0 => Ok(a * WHOLE / b),
        _ => Err(Error::new(format!("no length: {text}"))),
    }
}

/// The name a note of a scale has in Dutch and in Italian, and its pitch class.
const NAMES: [(&str, &str, i32); 7] = [
    ("c", "do", 0),
    ("d", "re", 2),
    ("e", "mi", 4),
    ("f", "fa", 5),
    ("g", "sol", 7),
    ("a", "la", 9),
    ("b", "si", 11),
];

fn notes(music: &str, from: Option<i32>) -> std::result::Result<Vec<Note>, String> {
    let italian = music.contains("sol");
    // Of the last note, without its accidental: its place among the C's of all
    // octaves counted in steps.
    let mut last = from.map(|from| {
        7 * from.div_euclid(12) + [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][from.rem_euclid(12) as usize]
    });
    let mut at = 0;
    let mut length = WHOLE / 4;
    let mut out: Vec<Note> = Vec::new();
    let mut tied = false;
    // Whether small notes are to come: one, or those between braces.
    let (mut small, mut group) = (false, false);
    let mut before: Option<u8> = None;
    for word in music.split_whitespace() {
        if word == "{" || word == "}" {
            group = word == "{";
            small &= group;
            continue;
        }
        // Signs written right after a note, without a space.
        let mut pieces = word.split_inclusive('\\').map(|p| p.trim_end_matches('\\'));
        let first = pieces.next().unwrap_or_default();
        if !first.is_empty() {
            let Some((pitch, rest)) = note(first, italian, &mut last) else {
                if first == "~" {
                    tied = true;
                    continue;
                }
                return Err(format!("not read: {word}"));
            };
            if !rest.is_empty() {
                length = lasts(rest).ok_or_else(|| format!("no length: {word}"))?;
            }
            if small {
                small = group;
                before = pitch;
            } else {
                let key = if word.contains("\\rest") { None } else { pitch };
                match out.last_mut() {
                    Some(before) if tied && before.key == key => before.length += length,
                    _ => out.push(Note {
                        key,
                        start: at,
                        length,
                        sign: before.map(|_| Sign::Lean),
                        small: before.take(),
                    }),
                }
                at += length;
                tied = false;
            }
        }
        for name in pieces {
            let sign = match name {
                "" | "fermata" | "rest" => continue,
                "appoggiatura" | "grace" => {
                    small = true;
                    continue;
                }
                "trill" | "prall" => Sign::Trill,
                "mordent" => Sign::Mordent,
                "turn" => Sign::Turn,
                _ => return Err(format!("not known: \\{name}")),
            };
            if let Some(note) = out.last_mut() {
                note.sign = Some(sign);
            }
        }
    }
    Ok(out)
}

/// The key of the note or rest that `word` starts with, and what
/// follows: its length.
fn note<'a>(word: &'a str, italian: bool, last: &mut Option<i32>) -> Option<(Option<u8>, &'a str)> {
    if let Some(rest) = word.strip_prefix(['r', 's', 'R'])
        && (rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_digit()))
    {
        return Some((None, rest));
    }
    let name = |&(dutch, other, class): &(&'static str, &'static str, i32)| {
        let rest = word.strip_prefix(if italian { other } else { dutch })?;
        Some((class, rest))
    };
    let (step, (class, mut rest)) = (0..)
        .zip(NAMES.iter().map(name))
        .find_map(|(i, n)| Some((i, n?)))?;
    let mut class = class;
    // Dutch shortens `ees` and `aes`.
    if let (false, 4 | 9, Some(after)) = (italian, class, rest.strip_prefix('s')) {
        class -= 1;
        rest = after;
    }
    for (sharp, by) in if italian {
        [("d", 1), ("b", -1)]
    } else {
        [("is", 1), ("es", -1)]
    } {
        while let Some(after) = rest.strip_prefix(sharp) {
            class += by;
            rest = after;
        }
    }
    // The nearest of its name, up or down by at most three steps; or in the octave
    // below middle C.
    let mut place = match *last {
        Some(last) => last - (last - step + 3).rem_euclid(7) + 3,
        None => 7 * 4 + step,
    };
    loop {
        rest = match rest.as_bytes().first() {
            Some(b'\'') => {
                place += 7;
                &rest[1..]
            }
            Some(b',') => {
                place -= 7;
                &rest[1..]
            }
            Some(b'!' | b'?') => &rest[1..],
            _ => break,
        };
    }
    if last.is_some() {
        *last = Some(place);
    }
    let key = u8::try_from(12 * place.div_euclid(7) + class).ok()?;
    Some((Some(key), rest))
}

/// A length as written: `8.`, `8.*5/6`, `1*3`.
fn lasts(text: &str) -> Option<i64> {
    let text = text.trim_end_matches(',');
    let (text, times) = match text.split_once('*') {
        Some((text, times)) => (text, times.split_once('/').unwrap_or((times, "1"))),
        None => (text, ("1", "1")),
    };
    let digits = text.trim_end_matches('.');
    let plain = WHOLE / digits.parse::<i64>().ok()?;
    let dots = (text.len() - digits.len()) as u32;
    let length = 2 * plain - plain / 2i64.pow(dots);
    Some(length * times.0.parse::<i64>().ok()? / times.1.parse::<i64>().ok()?)
}
