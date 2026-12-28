//! Reads `melodies.txt`: as much of LilyPond's notation as the four tunes use.

use chiff_tune::{Error, Result};

/// The shortest unit all lengths are whole numbers of: a 192nd note.
pub const WHOLE: i64 = 192;

/// A note, or a rest where `key` is none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub key: Option<u8>,
    pub start: i64,
    pub length: i64,
    pub sign: Option<Sign>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Trill,
    Mordent,
    /// A small note before the note.
    Lean,
}

pub struct Piece {
    pub title: String,
    pub beat: i64,
    pub notes: Vec<Note>,
}

pub fn read(text: &str) -> Result<Vec<Piece>> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut from = 60;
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
        match line.split_once(' ') {
            Some(("title", title)) => {
                finish(&mut pieces, &mut music, from)?;
                pieces.push(Piece {
                    title: title.to_owned(),
                    beat: 0,
                    notes: Vec::new(),
                });
            }
            Some(("typeset" | "url" | "sha256", _)) => {}
            Some(("beat", length)) => {
                let piece = pieces.last_mut().ok_or_else(|| Error::new("no title"))?;
                piece.beat = fraction(length)?;
            }
            Some(("from", key)) => {
                from = key.parse().map_err(|_| Error::new(format!("from {key}")))?;
            }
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

fn notes(music: &str, from: i32) -> std::result::Result<Vec<Note>, String> {
    let italian = music.contains("sol");
    // Of the last note, without its accidental: its place among the C's of all
    // octaves counted in steps.
    let mut last = 7 * (from / 12) + [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6][from as usize % 12];
    let mut at = 0;
    let mut length = WHOLE / 4;
    let mut out: Vec<Note> = Vec::new();
    let (mut tied, mut small) = (false, false);
    for word in music.split_whitespace() {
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
                small = false;
                out.push(Note {
                    key: pitch,
                    start: at,
                    length: 0,
                    sign: None,
                });
            } else {
                let key = if word.contains("\\rest") { None } else { pitch };
                match out.last_mut() {
                    Some(before) if tied && before.key == key => before.length += length,
                    _ => out.push(Note {
                        key,
                        start: at,
                        length,
                        sign: None,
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
                _ => return Err(format!("not known: \\{name}")),
            };
            if let Some(note) = out.last_mut() {
                note.sign = Some(sign);
            }
        }
    }
    // A small note is a sign on the next.
    for i in 1..out.len() {
        if out[i - 1].length == 0 && out[i].sign.is_none() {
            out[i].sign = Some(Sign::Lean);
        }
    }
    out.retain(|note| note.length > 0);
    Ok(out)
}

/// The key of the note or rest that `word` starts with, and what
/// follows: its length.
fn note<'a>(word: &'a str, italian: bool, last: &mut i32) -> Option<(Option<u8>, &'a str)> {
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
    // The nearest of its name, up or down by at most three steps.
    let mut place = *last - (*last - step + 3).rem_euclid(7) + 3;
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
    *last = place;
    let key = u8::try_from(12 * place.div_euclid(7) + class).ok()?;
    Some((Some(key), rest))
}

/// A length as written: `8.`, `8.*5/6`.
fn lasts(text: &str) -> Option<i64> {
    let text = text.trim_end_matches(',');
    let (text, times) = match text.split_once('*') {
        Some((text, times)) => (text, times.split_once('/')?),
        None => (text, ("1", "1")),
    };
    let digits = text.trim_end_matches('.');
    let plain = WHOLE / digits.parse::<i64>().ok()?;
    let dots = (text.len() - digits.len()) as u32;
    let length = 2 * plain - plain / 2i64.pow(dots);
    Some(length * times.0.parse::<i64>().ok()? / times.1.parse::<i64>().ok()?)
}
