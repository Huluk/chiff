//! One instrument's notes, and the track they make.

use chiff::improvise::emphasis_for;
use chiff::{
    Capability, Event, Instrument, InstrumentKind, Lead, MAX_NOTE, Micros, PianoPedal, Pitch,
    Strength, Style, Track, TrackHit, TrackNote,
};

use crate::general;

/// The velocity of a note at 0 dB, taken as mezzo-forte, as MuseScore writes
/// it. By judgement: keyboards differ, and General MIDI leaves it to the synthesiser.
const MEZZO_FORTE: u8 = 80;

/// How soft a level of 0 is, which the formula has at minus infinity.
const SILENT_DB: f64 = -120.0;

/// The shortest a note is held: chiff refuses one of no length, which files
/// have, and which rings on under the pedal.
const SHORTEST: Micros = Micros(1_000);

/// The notes of one instrument: of one track, one channel and one program, on
/// the percussion's channel of one key.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct MidiPart {
    /// The name of its track, if it has one.
    pub name: Option<String>,
    /// Its track in the file, from 0.
    pub track: usize,
    /// From 0 to 15.
    pub channel: u8,
    /// General MIDI's instrument, from 0 to 127, one less than its lists
    /// count; 0, a piano, where the file sets none. It says nothing of the
    /// percussion.
    pub program: u8,
    /// On channel 9, the tenth, General MIDI's percussion: the key that
    /// stands for its instrument.
    pub percussion: Option<u8>,
    /// In order of their start.
    pub notes: Vec<MidiNote>,
    /// Where the sustaining pedal moves and how far down it is from there on, to the
    /// nearest 10 %, for [`Track::pedal`].
    pub pedal: Vec<(Micros, PianoPedal)>,
}

/// A note of a part.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidiNote {
    /// From 0 to 127; 60 is C4.
    pub key: u8,
    pub start: Micros,
    /// How long its key is held, without the pedal.
    pub length: Micros,
    /// How hard its key is struck, from 1 to 127.
    pub velocity: u8,
    /// How far the pitch wheel bends it where it starts.
    pub cents: f64,
    /// Its channel's volume and expression where it starts, 0 for General
    /// MIDI's defaults.
    pub level_db: f64,
}

/// The piano's pedal at `value` of its controller, to the nearest 10 %, so that a pedal
/// that hovers does not give each note a depth of its own.
pub(crate) fn pedal_of(value: u8) -> PianoPedal {
    let tenths = (u32::from(value) * 20 + 127) / 254;
    PianoPedal::percent(10 * tenths as u8)
}

/// `value` against `full` in dB, by the curve General MIDI 2 has for
/// volume and expression, and the DLS standard for velocity too: 40 log10.
pub(crate) fn level_db(value: u8, full: u8) -> f64 {
    if value == 0 {
        return SILENT_DB;
    }
    40.0 * (f64::from(value) / f64::from(full)).log10()
}

/// What a velocity does on an instrument.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Touch {
    /// It sounds louder the harder its keys are struck.
    struck: bool,
    emphasised: bool,
}

impl Touch {
    pub(crate) fn of(instrument: &Instrument) -> Touch {
        let kind = instrument.kind();
        Touch {
            struck: !matches!(kind, InstrumentKind::Organ | InstrumentKind::Harpsichord),
            emphasised: instrument.supports(Capability::Emphasis),
        }
    }

    /// The gain in dB and the emphasis of a note struck at `velocity`.
    pub(crate) fn play(self, velocity: u8) -> (f64, f64) {
        let gain_db = if self.struck {
            level_db(velocity, MEZZO_FORTE)
        } else {
            0.0
        };
        let emphasis = if self.emphasised {
            emphasis_for(gain_db)
        } else {
            0.0
        };
        (gain_db, emphasis)
    }
}

impl MidiPart {
    /// The instrument General MIDI names, if chiff has it: the piano, the
    /// harpsichord, the church organ, the harp, the acoustic guitars, the
    /// clarinet, the flute, the piccolo, the claves and the metronome. None
    /// for any other: chiff puts no instrument in place of one it lacks.
    pub fn instrument(&self) -> Option<Instrument> {
        general::instrument(self.program, self.percussion)
    }

    /// The part played by `instrument`, that of [`MidiPart::instrument`] or
    /// one of the caller's choice, as loud and as strongly as the file has it:
    ///
    /// - in [`Style::Harmony`] with [`Lead::Equal`]; [`Style::Melody`] on the
    ///   voice, [`Style::Hits`] on the percussion. For a score written out at
    ///   one velocity, whose chords have no balance of their own, set the
    ///   track's `style` to a harmony of [`Lead::Highest`].
    /// - A velocity of 80 is 0 dB, one of 127 +8 dB, one of 40 −12 dB, the
    ///   channel's volume and expression added. Where the instrument has an
    ///   emphasis, it follows the velocity ([`emphasis_for`]). An organ and a
    ///   harpsichord sound as loud however their keys are struck, so there
    ///   the velocity is left out.
    /// - A note the pitch wheel bends as it starts is a [`Pitch::Exact`],
    ///   which a session's tuning does not reach; the others are keys.
    /// - The pedal is the track's. A note held for more than
    ///   [`chiff::MAX_NOTE`], a minute, ends there, and one of no
    ///   length is held for 1 ms.
    pub fn track(&self, instrument: Instrument) -> Track {
        let touch = Touch::of(&instrument);
        let hits = instrument.supports(Capability::Hit);
        let accented = self.percussion == Some(general::BELL);
        let event = |note: &MidiNote| {
            let (velocity_db, emphasis) = touch.play(note.velocity);
            let gain_db = velocity_db + note.level_db;
            if hits {
                let hit = TrackHit::new(note.start).gain_db(gain_db);
                return Event::Hit(if accented {
                    hit.strength(Strength::Accented)
                } else {
                    hit
                });
            }
            let pitch = match note.cents {
                0.0 => Pitch::Key(note.key),
                cents => Pitch::Exact {
                    key: note.key,
                    cents,
                },
            };
            let played = TrackNote::new(pitch, note.start, note.length.clamp(SHORTEST, MAX_NOTE));
            Event::Note(played.gain_db(gain_db).emphasis(emphasis))
        };
        let style = if hits {
            Style::Hits
        } else if instrument.supports(Capability::Harmony) {
            Style::Harmony(Lead::Equal)
        } else {
            Style::Melody
        };
        let events = self.notes.iter().map(event).collect();
        Track::new(instrument, style, events).pedal(self.pedal.clone())
    }
}
