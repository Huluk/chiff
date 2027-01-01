//! When the notes of a sound are heard to start.

use super::Renderer;
use super::render::piano_key;
use crate::error::Error;
use crate::instrument::cello::pizzicato;
use crate::instrument::{
    CelloTechnique, Instrument, cello, clarinet, flute, guitar, harp, harpsichord, organ,
    plain_tone, voice,
};
use crate::renderer::MAX_RENDER;
use crate::sound::{Chord, Note, Onset, Sound};
use crate::time::Micros;

impl Renderer {
    /// When `note` is heard to start, counted from its first sample: the
    /// release of a plucked string, the hammer's blow, a pipe or a voice as it
    /// finds its tone. To have a note heard at a time, start it this much
    /// sooner.
    ///
    /// Computed, not rendered: the first moment its tone is within 10 dB of
    /// the level it builds up to, as the instrument's model rises, to within
    /// some milliseconds of what its samples do. On the harpsichord it is 0, the
    /// click of the quill. Struck and plucked notes start at a point;
    /// blown, bowed and sung ones within a stretch of time, in which this is
    /// one moment. A voice may still slide onto its pitch there.
    ///
    /// It does not hang on [`Note::length`] but on the cello, whose short
    /// notes speak sooner, so it may lie past the end of a very short note.
    /// Refuses the notes [`Renderer::render`] refuses.
    pub fn attack_point(&self, note: &Note) -> Result<Micros, Error> {
        self.check(&Sound::Note(note.clone()))?;
        self.attack_point_of(note, false)
    }

    /// When each note of `chord` is heard to start, in the order of its `hz`,
    /// counted from the chord's first sample: its place in the strum or the
    /// roll, and [`Renderer::attack_point`] from there. Refuses the chords
    /// [`Renderer::render`] refuses.
    pub fn attack_points(&self, chord: &Chord) -> Result<Vec<Micros>, Error> {
        self.check(&Sound::Chord(chord.clone()))?;
        self.attack_points_of(chord)
    }

    /// [`Renderer::attack_points`] of `chord`, checked, or a clip's.
    pub(crate) fn attack_points_of(&self, chord: &Chord) -> Result<Vec<Micros>, Error> {
        let starts = self.check_chord(chord, MAX_RENDER)?;
        chord
            .hz
            .iter()
            .zip(starts)
            .enumerate()
            .map(|(i, (&hz, start))| {
                let note = Note {
                    key: chord.keys.get(i).copied(),
                    emphasis: chord.emphasis.get(i).copied().unwrap_or(0.0),
                    ..Note::new(chord.instrument.clone(), hz, chord.length).seed(chord.seed)
                };
                Ok(Micros(start.0 + self.attack_point_of(&note, true)?.0))
            })
            .collect()
    }

    /// [`Renderer::attack_point`] of `note`, checked, alone or `in_chord`.
    pub(crate) fn attack_point_of(&self, note: &Note, in_chord: bool) -> Result<Micros, Error> {
        let (hz, emphasis) = (note.hz, note.emphasis);
        let share = match note.onset {
            Onset::Natural => 1.0,
            Onset::Tongued { attack_fraction } => attack_fraction,
        };
        Ok(match &note.instrument {
            Instrument::PlainTone(_) => plain_tone::attack_point(),
            Instrument::Piano(piano) => piano_key(piano, note).attack_point(),
            Instrument::Harp(_) => harp::attack_point(hz, emphasis),
            Instrument::Harpsichord(_) => harpsichord::ATTACK_POINT,
            Instrument::Guitar(guitar) => guitar::attack_point(guitar, in_chord, emphasis),
            Instrument::Flute(flute) => {
                flute::attack_point(hz, share, flute::alone(flute.sound), emphasis)
            }
            Instrument::Clarinet(clarinet) => {
                clarinet::attack_point(hz, share, clarinet.sound, emphasis)
            }
            Instrument::Cello(cello) if cello.technique == CelloTechnique::Pizzicato => {
                pizzicato::attack_point(hz, emphasis)
            }
            Instrument::Cello(cello) => {
                cello::attack_point(cello, hz, note.length, share, self.sample_rate)
            }
            Instrument::Organ(organ) => {
                let stops = self.organ_stops(*organ)?;
                let key = organ::key_of(hz, note.key);
                organ::attack_point(stops, *organ, hz, key, self.sample_rate)
            }
            Instrument::Voice(sung) => voice::attack_point(sung, note.seed as i64),
            // No notes: refused before.
            Instrument::Claves(_) | Instrument::Metronome(_) => Micros(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Capability, Cello, CelloTechnique, Chord, Clarinet, Claves, Error, Flute, Guitar, Harp,
        Hit, Instrument, InstrumentKind, Micros, Note, Onset, Organ, Phone, Piano, Renderer,
        Singer, Spread, Voice,
    };

    fn at(note: &Note) -> i64 {
        Renderer::new(48_000).unwrap().attack_point(note).unwrap().0
    }

    fn a4(instrument: Instrument) -> Note {
        Note::new(instrument, 440.0, Micros(1_000_000))
    }

    #[test]
    fn follows_how_a_note_is_played() {
        let tongued = |attack_fraction| Onset::Tongued { attack_fraction };
        for instrument in [
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::Cello(Cello::default()),
        ] {
            let note = || a4(instrument.clone());
            assert!(at(&note().onset(tongued(0.4))) < at(&note()));
            assert_eq!(at(&note().onset(tongued(1.0))), at(&note()));
        }
        for instrument in [
            Instrument::Piano(Piano::default()),
            Instrument::Harp(Harp::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
        ] {
            let note = || a4(instrument.clone());
            assert!(at(&note().emphasis(-1.0)) > at(&note()));
        }
        let voice = || Voice::new(Singer::female());
        let hum = voice().phone(Phone::Hum);
        assert!(at(&a4(Instrument::Voice(hum))) < at(&a4(Instrument::Voice(voice()))));
    }

    #[test]
    fn hangs_on_the_length_on_the_bowed_cello_alone() {
        for (instrument, same) in [
            (Instrument::Flute(Flute::default()), true),
            (Instrument::Harp(Harp::default()), true),
            (
                Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
                true,
            ),
            (Instrument::Cello(Cello::default()), false),
        ] {
            let note = |length| Note::new(instrument.clone(), 440.0, Micros(length));
            assert_eq!(at(&note(50_000)) == at(&note(1_000_000)), same);
        }
    }

    /// Each note from its own start, in the order the chord has them.
    #[test]
    fn follows_the_notes_of_a_chord() {
        let renderer = Renderer::new(48_000).unwrap();
        let hz = vec![440.0, 220.0, 330.0];
        let starts = [20_000, 0, 70_000].map(Micros);
        for instrument in [
            Instrument::Harp(Harp::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Piano(Piano::default()),
            Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
        ] {
            let chord = |starts: [Micros; 3]| {
                Chord::new(instrument.clone(), hz.clone(), Micros(1_000_000))
                    .spread(Spread::Offsets(starts.to_vec()))
            };
            let together = renderer.attack_points(&chord([Micros(0); 3])).unwrap();
            let apart = renderer.attack_points(&chord(starts)).unwrap();
            for i in 0..3 {
                assert_eq!(apart[i].0, together[i].0 + starts[i].0);
            }
        }
        let harp = Instrument::Harp(Harp::default());
        let roll = Chord::new(harp, hz, Micros(1_000_000));
        let roll = renderer.attack_points(&roll).unwrap();
        assert!(roll[1] < roll[2] && roll[2] < roll[0]);
    }

    #[test]
    fn refuses_what_is_not_rendered() {
        let renderer = Renderer::new(48_000).unwrap();
        let harp = || Instrument::Harp(Harp::default());
        let flute = || Instrument::Flute(Flute::default());
        let unsupported = |instrument, what| Error::Unsupported { instrument, what };
        assert!(matches!(
            renderer.attack_point(&Note::new(harp(), 0.0, Micros(1))),
            Err(Error::InvalidPitch { .. })
        ));
        assert!(matches!(
            renderer.attack_point(&a4(Instrument::Organ(Organ::default()))),
            Err(Error::MissingData(_))
        ));
        assert_eq!(
            renderer.attack_points(&Chord::new(flute(), vec![440.0], Micros(1))),
            Err(unsupported(InstrumentKind::Flute, Capability::Chord))
        );
        let claves = Instrument::Claves(Claves::default());
        assert_eq!(Hit::attack_point_of(&claves), Ok(Micros(0)));
        assert_eq!(
            renderer.attack_point(&a4(claves)),
            Err(unsupported(InstrumentKind::Claves, Capability::Note))
        );
        assert_eq!(
            Hit::attack_point_of(&harp()),
            Err(unsupported(InstrumentKind::Harp, Capability::Hit))
        );
    }
}
