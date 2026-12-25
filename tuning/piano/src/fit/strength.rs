//! What emphasis changes: how much more each partial rises from a softer
//! stroke to a harder one than the note as a whole does.

use super::grid::{COLUMNS, ROWS, Reading, between, dot, follow, hz_of, smooth, table};
use super::{AT, Note, Source, whole};
use chiff::tuning::{PIANO_KEYS as KEYS, PIANO_NUMBERS as NUMBERS, PianoTable};

/// How much louder than mezzo-forte the note of an emphasis of 1 is taken to
/// be, and how much softer that of -1, in dB.
const LOUDER: f64 = 11.0;
const SOFTER: f64 = 13.0;

/// Two strokes tell where the notes are at least this many dB apart.
const APART: f64 = 2.5;

/// The tables of an emphasis of 1 and of -1 of `pianos`, each with its notes.
/// `scaled` scales each stroke's change to a note as much louder or softer;
/// else it counts as recorded. `most` holds how far each of them may go, in dB: beyond, the softer strokes
/// sink into the noise.
pub(super) fn strengths(
    pianos: &[(&Source, Vec<&Note>)],
    scaled: bool,
    most: [f64; 2],
) -> [PianoTable; 2] {
    let of = |strokes: fn(&Source) -> &[(u8, u8)], db: f64, most: f64| {
        let readings: Vec<_> = pianos
            .iter()
            .enumerate()
            .flat_map(|(i, (source, notes))| {
                let strokes = strokes(source).iter();
                strokes.flat_map(move |&pair| changes(i, source, notes, pair, scaled.then_some(db)))
            })
            .collect();
        fit(&readings, scaled).map(|row| row.map(|v| v.min(most)))
    };
    let strong = of(|s| s.strong, LOUDER, most[0]);
    let gentle = of(|s| s.gentle, SOFTER, most[1]);
    [strong, gentle.map(|row| row.map(|v| 0.0 - v))]
}

/// A change, and whether the softer partial stands clear of its noise: else it
/// changed at least that much.
type Change = (Reading, bool);

/// How the partials of the piano `at` change from its layer `softer` to
/// `harder`, for a note `db` louder as a whole, or as recorded.
fn changes(
    at: usize,
    source: &Source,
    notes: &[&Note],
    (softer, harder): (u8, u8),
    db: Option<f64>,
) -> Vec<Change> {
    let mut changes = Vec::new();
    let of = |key: u8, layer: u8| -> Vec<&Note> {
        let own = notes.iter().filter(|n| n.key == key && n.layer == layer);
        own.copied().collect()
    };
    for key in 0..=127 {
        let (soft, hard) = (of(key, softer), of(key, harder));
        if soft.is_empty() || hard.is_empty() {
            continue;
        }
        for i in 0..soft.len().max(hard.len()) {
            let (soft, hard) = (soft[i % soft.len()], hard[i % hard.len()]);
            let louder = whole(hard) - whole(soft);
            if db.is_some() && louder < APART {
                continue;
            }
            for (n, (s, h)) in soft.partials.iter().zip(&hard.partials).enumerate() {
                let (Some(level), Some(noise)) = (h.levels[AT], h.between[AT]) else {
                    continue;
                };
                if h.hz < source.from_hz || level <= noise + 6.0 {
                    continue;
                }
                let Some(before) = s.level(AT) else {
                    continue;
                };
                let clear =
                    matches!((s.levels[AT], s.between[AT]), (Some(l), Some(b)) if l > b + 4.0);
                let change = level - before - louder;
                let reading = Reading {
                    piano: at,
                    share: 1.0,
                    key: f64::from(key),
                    n: (n + 1) as f64,
                    value: db.map_or(change, |db| change / louder * db),
                    weight: if clear || db.is_none() { 1.0 } else { 0.5 },
                };
                changes.push((reading, clear));
            }
        }
    }
    changes
}

/// The table that follows `changes`, against the fundamental, never falling
/// from partial to partial. `scaled`, partials that sank into the noise count
/// only where they changed more than the others tell.
fn fit(changes: &[Change], scaled: bool) -> PianoTable {
    let even = smooth(1.5, 1.0);
    let first = changes.iter().filter(|(_, clear)| *clear || !scaled);
    let first: Vec<Reading> = first.map(|c| c.0).collect();
    let mut values = follow(&first, &even, 1e-6);
    for _ in 0..if scaled { 4 } else { 0 } {
        let telling: Vec<Reading> = changes
            .iter()
            .filter(|(r, clear)| *clear || r.value > dot(&between(r.key, r.n), &values))
            .map(|c| c.0)
            .collect();
        values = follow(&telling, &even, 1e-6);
    }
    let mut table = table(&values);
    for row in 0..ROWS {
        let first = table[row][0];
        let mut before = 0.0;
        for column in 0..COLUMNS {
            // Hardly recorded above 9 kHz.
            let heard = hz_of(KEYS[row]) * NUMBERS[column] <= 9000.0;
            let value = if heard {
                table[row][column] - first
            } else {
                before
            };
            before = f64::max(before, value);
            table[row][column] = before;
        }
    }
    table
}
