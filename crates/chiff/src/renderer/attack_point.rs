//! When the notes of a sound are heard to start.

use super::Renderer;
use super::check::{check_vibrato, unsupported};
use super::render::piano_key;
use crate::error::Error;
use crate::instrument::{
    Capability, Instrument, OrganTouch, cello, clarinet, flute, guitar, harp, harpsichord, organ,
    plain_tone, voice,
};
use crate::renderer::MAX_RENDER;
use crate::sound::{Chord, Hit, Note, Onset, Run, Sound, Step};
use crate::synth::attack_point::NoteStart;
use crate::time::Micros;

/// When a note of a run or a track is heard ([`Renderer::run_attack_points`],
/// [`crate::Session::attack_points`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeardNote {
    /// The step of the run or the event of the track that it is, from 0.
    pub event: usize,
    /// Which pitch of a chord it is, from 0; 0 for any other note.
    pub note: usize,
    /// When it is heard, from the first sample of the run or the start of the
    /// track.
    pub at: Micros,
    /// Whether it has an attack of its own. One slurred to the note before has
    /// none: it is heard where the pitch changes. Nor has one that a sounding
    /// note of its pitch is held through: it is as it is written.
    pub attacked: bool,
}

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

    /// Where each note of `run` is heard, in order, counted from the run's
    /// first sample: each as it is joined to the one before. A rest has none, so
    /// [`HeardNote::event`] tells the step. Refuses the runs
    /// [`Renderer::render`] refuses.
    pub fn run_attack_points(&self, run: &Run) -> Result<Vec<HeardNote>, Error> {
        match &run.instrument {
            Instrument::Voice(sung) => self.check_sung(sung, run)?,
            Instrument::Organ(organ) if organ.touch == OrganTouch::Articulated => {
                self.organ_stops(*organ)?;
                return Err(unsupported(&run.instrument, Capability::Run));
            }
            instrument if !instrument.supports(Capability::Run) => {
                return Err(unsupported(instrument, Capability::Run));
            }
            instrument => {
                match instrument {
                    Instrument::Flute(flute) => check_vibrato(flute.vibrato)?,
                    Instrument::Cello(cello) => check_vibrato(cello.vibrato)?,
                    Instrument::Organ(organ) => {
                        self.organ_stops(*organ)?;
                    }
                    _ => {}
                }
                self.check_run(run)?;
            }
        }
        let steps = run.steps.iter().enumerate();
        let notes = steps.filter(|(_, step)| matches!(step, Step::Note(_)));
        let starts = self.starts_in(run)?;
        Ok(notes
            .zip(starts)
            .map(|((event, _), start)| HeardNote {
                event,
                note: 0,
                at: start.at,
                attacked: start.attacked,
            })
            .collect())
    }

    /// Where the notes of `sound`, a clip of a track, are heard; none of a
    /// release.
    pub(crate) fn starts_of(&self, sound: &Sound) -> Result<Vec<NoteStart>, Error> {
        let attacked = |at| NoteStart { at, attacked: true };
        Ok(match sound {
            Sound::Note(note) => vec![attacked(self.attack_point_of(note, false)?)],
            Sound::Chord(chord) => {
                let starts = self.attack_points_of(chord)?;
                starts.into_iter().map(attacked).collect()
            }
            Sound::Run(run) => self.starts_in(run)?,
            Sound::Hit(hit) => vec![attacked(Hit::attack_point_of(&hit.instrument)?)],
            Sound::Release(_) => Vec::new(),
        })
    }

    /// Where the notes of `run`, checked, are heard.
    fn starts_in(&self, run: &Run) -> Result<Vec<NoteStart>, Error> {
        let (steps, rate) = (&run.steps, self.sample_rate);
        Ok(match &run.instrument {
            Instrument::Flute(flute) => flute::run::attack_points(steps, flute, rate),
            Instrument::Clarinet(clarinet) => {
                clarinet::run::attack_points(steps, clarinet.sound, rate)
            }
            Instrument::Cello(cello) => match &run.passage {
                Some(passage) => cello::passage::attack_points(cello, run, passage, rate),
                None => cello::run_attack_points(cello, steps, rate),
            },
            Instrument::Organ(organ) => {
                organ::run::attack_points(self.organ_stops(*organ)?, *organ, steps, rate)
            }
            Instrument::Voice(sung) => voice::run_attack_points(steps, sung, run.seed as i64),
            Instrument::Guitar(guitar) => guitar::run_attack_points(guitar, steps),
            _ => return Err(unsupported(&run.instrument, Capability::Run)),
        })
    }

    /// [`Renderer::attack_points`] of `chord`, checked, or a clip's.
    fn attack_points_of(&self, chord: &Chord) -> Result<Vec<Micros>, Error> {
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
    fn attack_point_of(&self, note: &Note, in_chord: bool) -> Result<Micros, Error> {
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
            Instrument::Flute(flute) => flute::attack_point(hz, share, flute::alone(flute.sound)),
            Instrument::Clarinet(clarinet) => {
                clarinet::attack_point(hz, share, clarinet.sound, emphasis)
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
        Capability, Cello, Chord, Clarinet, Claves, Error, Flute, Guitar, Harp, Hit, Instrument,
        InstrumentKind, Join, Micros, Note, Onset, Organ, Phone, Piano, Renderer, Run, Singer,
        Sound, Spread, Step, Voice,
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
        ] {
            let note = || a4(instrument.clone());
            assert!(at(&note().emphasis(-1.0)) > at(&note()));
        }
        let voice = || Voice::new(Singer::female());
        let hum = voice().phone(Phone::Hum);
        assert!(at(&a4(Instrument::Voice(hum))) < at(&a4(Instrument::Voice(voice()))));
    }

    #[test]
    fn hangs_on_the_length_on_the_cello_alone() {
        for (instrument, same) in [
            (Instrument::Flute(Flute::default()), true),
            (Instrument::Harp(Harp::default()), true),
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

    /// A rest has none, and a run is refused as it is when rendered.
    #[test]
    fn follows_the_steps_of_a_run() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let guitar = Instrument::Guitar(Guitar::default());
        let ms = Micros::from_millis;
        let steps = vec![
            Step::rest(ms(100)),
            Step::note(220.0, ms(300)),
            Step::joined(247.0, ms(300), Join::Slur),
            Step::rest(ms(100)),
            Step::note(220.0, ms(300)),
        ];
        let run = Run::new(guitar, steps);
        let heard = renderer.run_attack_points(&run).unwrap();
        let listed: Vec<_> = heard
            .iter()
            .map(|n| (n.event, n.at.0, n.attacked))
            .collect();
        let pluck = heard[0].at.0 - 100_000;
        let expected = [
            (1, 100_000 + pluck, true),
            (2, 400_000 + pluck, false),
            (4, 800_000 + pluck, true),
        ];
        assert_eq!(listed, expected);

        let refused = [
            Run::new(Instrument::Harp(Harp::default()), run.steps.clone()),
            Run::new(Instrument::Organ(Organ::default()), run.steps.clone()),
            Run::new(Instrument::Flute(Flute::default().vibrato(-1.0)), run.steps),
            Run::new(
                Instrument::Voice(Voice::new(Singer::female())),
                vec![Step::note(-1.0, ms(100))],
            ),
        ];
        for run in refused {
            let error = renderer.run_attack_points(&run).unwrap_err();
            assert_eq!(Err(error), renderer.render(&Sound::Run(run)).map(|_| ()));
        }
    }
}
