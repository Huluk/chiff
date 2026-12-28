//! chiff's ornaments on the plain tunes of the scores, to set the prices by.

use chiff::arrange::tuning::{Written, chosen_by, closing, way};
use chiff::arrange::{Bars, Harmony, OrnamentStyle, track_chords, track_key};
use chiff::{Event, Harpsichord, Instrument, Micros, Ornament, Pitch, Style, Track, TrackNote};
use chiff_tune::score::Piece;
use chiff_tune::{Error, Result};

use crate::fit::{Composer, Kind, Place, composer, lasts, places};

/// How many times each tune is played, each with another seed.
const SEEDS: u64 = 12;

/// A tune without its signs, and where these were.
pub struct Plain {
    track: Track,
    bars: Bars,
    harmony: Harmony,
    pub composer: Composer,
    pub places: Vec<Place>,
    pub turns: u32,
}

pub fn plain(piece: &Piece) -> Result<Plain> {
    let failed = |e: chiff::arrange::HandError| Error::new(format!("{}: {e}", piece.title));
    // The first bar is whole, with rests before an upbeat.
    let rest = if piece.upbeat == 0 {
        0
    } else {
        piece.bar - piece.upbeat
    };
    let time = |at: i64| Micros(lasts(piece, at + rest));
    let notes = piece.notes.iter().filter_map(|note| {
        let start = time(note.start);
        let length = Micros(time(note.start + note.length).0 - start.0);
        Some(Event::Note(TrackNote::new(
            Pitch::Key(note.key?),
            start,
            length,
        )))
    });
    let harpsichord = Instrument::Harpsichord(Harpsichord::default());
    let track = Track::new(harpsichord, Style::Melody, notes.collect());
    let end = piece
        .notes
        .last()
        .map_or(0, |note| note.start + note.length)
        + rest;
    let lines = (end + piece.bar - 1) / piece.bar;
    let starts = (0..=lines)
        .map(|bar| Micros(lasts(piece, bar * piece.bar)))
        .collect();
    // A beat of 3/8 has three parts.
    let division = if piece.beat % 9 == 0 { 3 } else { 2 };
    let bars = Bars::new(starts, (piece.bar / piece.beat) as u8).division(division);
    let key = track_key(&track, &bars).map_err(failed)?;
    let key = key.ok_or_else(|| Error::new(format!("{}: no key", piece.title)))?;
    let chords = track_chords(&track, &bars, key).map_err(failed)?;
    let harmony = Harmony::new(key, chords);
    let (places, turns) = places(piece, &closing(&track, &bars, &harmony))?;
    Ok(Plain {
        harmony,
        track,
        bars,
        composer: composer(piece)?,
        places,
        turns,
    })
}

/// How many of each kind chiff plays in `plain` by the way a note is come to, for each
/// time it is played.
pub fn played(plain: &Plain, written: &Written, amount: f64) -> [[f64; 7]; 3] {
    let mut counts = [[0.0; 7]; 3];
    let key = |at: usize| match &plain.track.events[at] {
        Event::Note(TrackNote {
            pitch: Pitch::Key(key),
            ..
        }) => i16::from(*key),
        _ => 0,
    };
    for seed in 0..SEEDS {
        let track = plain.track.clone().seed(seed);
        let style = OrnamentStyle::Harpsichord;
        let harmony = Some(&plain.harmony);
        let signs = chosen_by(written, &track, &plain.bars, style, amount, harmony);
        for (at, sign) in signs.unwrap_or_default() {
            let kind = match sign {
                Ornament::Mordent => Kind::Mordent,
                Ornament::LeanAbove | Ornament::LeanBelow | Ornament::PortDeVoix => Kind::SmallNote,
                _ => Kind::Trill,
            };
            let from = way(at.checked_sub(1).map(|before| key(at) - key(before)));
            counts[kind as usize][from] += 1.0 / SEEDS as f64;
        }
    }
    counts
}
