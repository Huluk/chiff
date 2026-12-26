//! Which of General MIDI's instruments chiff has.

use chiff::{
    Claves, Flute, FluteKind, FluteSound, Guitar, GuitarKind, Harp, Harpsichord, Instrument,
    Metronome, Organ, Piano,
};

/// The percussion's key for a metronome's click, and for its bell, its
/// accent.
const CLICK: u8 = 33;
pub(crate) const BELL: u8 = 34;
const CLAVES: u8 = 75;

/// The instrument of `program`, counted from 0, or of the `percussion`'s key.
/// Only one that chiff models: no electric guitar as an acoustic one, no
/// oboe as a clarinet.
pub(crate) fn instrument(program: u8, percussion: Option<u8>) -> Option<Instrument> {
    if let Some(key) = percussion {
        return match key {
            CLICK | BELL => Some(Instrument::Metronome(Metronome::default())),
            CLAVES => Some(Instrument::Claves(Claves::default())),
            _ => None,
        };
    }
    let guitar = |kind| Instrument::Guitar(Guitar::default().kind(kind));
    Some(match program {
        // The acoustic grand and the bright one.
        0 | 1 => Instrument::Piano(Piano::default()),
        6 => Instrument::Harpsichord(Harpsichord::default()),
        19 => Instrument::Organ(Organ::default()),
        24 => guitar(GuitarKind::Classical),
        25 => guitar(GuitarKind::FlatTop),
        46 => Instrument::Harp(Harp::default()),
        71 => Instrument::Clarinet(chiff::Clarinet::default()),
        72 => {
            let piccolo = FluteSound::Only(FluteKind::Piccolo);
            Instrument::Flute(Flute::default().sound(piccolo))
        }
        73 => Instrument::Flute(Flute::default()),
        _ => return None,
    })
}
