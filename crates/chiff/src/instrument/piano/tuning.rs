//! What the recipes of the pianos read and render: their tables.

use super::strings::Struck;
use super::tables::{KEYS, NUMBERS, Table};
use super::{END, PEAK, fade, kinds};
use crate::instrument::PianoKind;
use crate::synth::additive::finish_tone;
use crate::synth::loudness::with_dying_loudness;
use crate::time::Micros;

/// The keys of the rows of a [`PianoTable`].
pub const PIANO_KEYS: [f64; 10] = KEYS;

/// The numbers of the partials of its columns.
pub const PIANO_NUMBERS: [f64; 12] = NUMBERS;

/// A value for each key and number.
pub type PianoTable = Table;

/// A kind of piano's tables of partials.
#[derive(Debug, Clone, PartialEq)]
pub struct PianoTables {
    /// The level each partial starts at in dB, struck mezzo-forte.
    pub level: PianoTable,
    /// The logarithm of the loss per second of its faster part.
    pub fast: PianoTable,
    /// That of its slower part.
    pub slow: PianoTable,
    /// Where the slower part starts, in dB against both.
    pub rest: PianoTable,
    /// What an emphasis of 1 adds, in dB, before the factor of the kind.
    pub strong: PianoTable,
    /// What an emphasis of -1 adds.
    pub gentle: PianoTable,
}

/// The tables `kind` ships with.
pub fn piano_tables(kind: PianoKind) -> PianoTables {
    let kind = kinds::kind(kind);
    PianoTables {
        level: *kind.level,
        fast: *kind.fast,
        slow: *kind.slow,
        rest: *kind.rest,
        strong: *kind.strong,
        gentle: *kind.gentle,
    }
}

/// The note at `hz` of seed 0, its pedal up, as `kind` would sound with
/// `tables`, until its dampers fall: with its own tables, its note to the bit.
/// It ends at `length`, where the note would be let go.
pub fn piano_note(
    kind: PianoKind,
    tables: &PianoTables,
    hz: f64,
    emphasis: f64,
    length: Micros,
    rate: u32,
) -> Vec<f32> {
    let kind = kinds::Kind {
        level: &tables.level,
        fast: &tables.fast,
        slow: &tables.slow,
        rest: &tables.rest,
        strong: &tables.strong,
        gentle: &tables.gentle,
        ..*kinds::kind(kind)
    };
    let struck = Struck::new(&kind, hz, emphasis, false, 0, rate);
    let (mut sound, _) = struck.sound(length, END);
    let mut out = Vec::new();
    finish_tone(&mut sound, rate, fade(hz), PEAK, &mut out);
    with_dying_loudness(&mut out, Micros(0), rate, &mut Vec::new());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Instrument, Note, Piano, Renderer, Sound};

    #[test]
    fn its_own_tables_give_its_own_note() {
        for kind in [PianoKind::Grand, PianoKind::Upright] {
            for (hz, emphasis) in [(65.4, -1.0), (440.0, 0.0), (1046.5, 0.5)] {
                let length = Micros::from_millis(700);
                let piano = Instrument::Piano(Piano::default().kind(kind));
                let note = Note::new(piano, hz, length).emphasis(emphasis);
                let mut renderer = Renderer::new(48_000).unwrap();
                let whole = renderer.render(&Sound::Note(note)).unwrap().samples;
                let own = piano_note(kind, &piano_tables(kind), hz, emphasis, length, 48_000);
                // The dampers fall later in the note.
                let held = 48 * 540 - 100;
                assert!(own[..held] == whole[..held], "{kind:?} {hz}");
            }
        }
    }
}
