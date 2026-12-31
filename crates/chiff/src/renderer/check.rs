//! Whether a sound can be rendered.

use super::{MAX_NOTE, MAX_RUN, Renderer};
use crate::error::{DataSet, Error};
use crate::instrument::{
    Capability, Harpsichord, Instrument, Organ, OrganStops, Voice, cello, guitar, harp,
    harpsichord, organ, piano, plain_tone, voice,
};
use crate::sound::{Chord, Join, MAX_BOOST_DB, Note, Onset, Run, Sound, Spread, Step};
use crate::time::Micros;

impl Renderer {
    /// The organ's stops, if given, for a registration of any stops.
    pub(super) fn organ_stops(&self, organ: Organ) -> Result<&'static OrganStops, Error> {
        let stops = self.data.organ.ok_or(Error::MissingData(DataSet::Organ))?;
        if organ.registration.is_empty() {
            return Err(Error::InvalidRegistration);
        }
        Ok(stops)
    }

    /// Whether `sound`, a note or a chord, can be rendered, as
    /// [`Renderer::render`] checks it.
    pub(crate) fn check(&self, sound: &Sound) -> Result<(), Error> {
        match sound {
            Sound::Note(note) if !note.instrument.supports(Capability::Note) => {
                Err(unsupported(&note.instrument, Capability::Note))
            }
            Sound::Note(note) => {
                match &note.instrument {
                    Instrument::Flute(flute) => check_vibrato(flute.vibrato)?,
                    Instrument::Cello(cello) => check_vibrato(cello.vibrato)?,
                    Instrument::Harpsichord(harpsichord) => check_harpsichord(harpsichord)?,
                    Instrument::Organ(organ) => {
                        self.organ_stops(*organ)?;
                    }
                    Instrument::Voice(sung) => voice::check(sung)?,
                    _ => {}
                }
                self.check_note(note, MAX_NOTE)
            }
            Sound::Chord(chord) if !chord.instrument.supports(Capability::Chord) => {
                Err(unsupported(&chord.instrument, Capability::Chord))
            }
            Sound::Chord(chord) => {
                if let Instrument::Organ(organ) = chord.instrument {
                    self.organ_stops(organ)?;
                }
                if let Instrument::Harpsichord(harpsichord) = &chord.instrument {
                    check_harpsichord(harpsichord)?;
                }
                self.check_chord(chord, MAX_NOTE).map(|_| ())
            }
            Sound::Release(note) => self.check_release(note),
            Sound::Run(_) | Sound::Hit(_) => Ok(()),
        }
    }

    /// As [`Renderer::check`], but a flute's vibrato left unchecked: a
    /// track checks it after its events.
    pub(crate) fn check_event(&self, sound: &Sound) -> Result<(), Error> {
        match sound {
            Sound::Note(note) if matches!(note.instrument, Instrument::Flute(_)) => {
                self.check_note(note, MAX_NOTE)
            }
            _ => self.check(sound),
        }
    }

    /// When each note of `chord` starts, if it can be rendered: its
    /// pitches, its length, at most `longest`, accent (index, then boost),
    /// emphases and spread checked in that order.
    pub(crate) fn check_chord(&self, chord: &Chord, longest: Micros) -> Result<Vec<Micros>, Error> {
        let notes = chord.hz.len();
        for (i, &hz) in chord.hz.iter().enumerate() {
            self.check_pitch(&chord.instrument, hz, chord.keys.get(i).copied(), Some(i))?;
        }
        check_length(chord.length, longest)?;
        if let Some(accent) = &chord.accent {
            if accent.index >= notes {
                return Err(Error::AccentOutOfRange {
                    index: accent.index,
                    notes,
                });
            }
            if !accent.boost_db.is_finite() || accent.boost_db > MAX_BOOST_DB {
                return Err(Error::InvalidBoost {
                    boost_db: accent.boost_db,
                });
            }
        }
        check_emphases(&chord.instrument, &chord.emphasis, notes)?;
        let offsets = match &chord.spread {
            Spread::Natural => Chord::natural_offsets(
                &chord.instrument,
                &chord.hz,
                chord.direction,
                &chord.emphasis,
                chord.seed,
            )?,
            Spread::Offsets(offsets) if offsets.len() != notes => {
                return Err(Error::InvalidSpread { at: None });
            }
            Spread::Offsets(offsets) => offsets.clone(),
        };
        if let Some(at) = offsets.iter().position(|&o| o.0 < 0 || o >= chord.length) {
            return Err(Error::InvalidSpread { at: Some(at) });
        }
        if matches!(chord.spread, Spread::Offsets(_)) && !offsets.contains(&Micros(0)) {
            return Err(Error::InvalidSpread { at: None });
        }
        Ok(offsets)
    }

    /// Whether `hz`, played on `key` if given, is a pitch from 1 Hz that
    /// `instrument` renders at the sample rate: below the highest its model
    /// states.
    fn check_pitch(
        &self,
        instrument: &Instrument,
        hz: f64,
        key: Option<u8>,
        at: Option<usize>,
    ) -> Result<(), Error> {
        let below = |limit: f64| (1.0..limit).contains(&hz);
        let half_rate = f64::from(self.sample_rate) / 2.0;
        let renders = match instrument {
            // Below half the sample rate.
            Instrument::PlainTone(_) => below(plain_tone::pitch_limit(self.sample_rate)),
            // Below 0.45 of the rate it renders at.
            Instrument::Piano(_) => below(piano::pitch_limit(self.sample_rate)),
            // From 1 Hz, below 0.45 of the rate it renders at, with its
            // string's first partial kept.
            Instrument::Harp(_) => harp::renders(hz, self.sample_rate),
            // From 1 Hz, with its first string's first partial below 0.45
            // of the sample rate.
            Instrument::Harpsichord(instrument) => {
                harpsichord::renders(instrument.registration, hz, self.sample_rate)
            }
            // From 1 Hz, below 0.45 of the rate it renders at.
            Instrument::Guitar(_) => below(guitar::pitch_limit(self.sample_rate)),
            // Below half the sample rate.
            Instrument::Flute(_) => below(half_rate),
            // Below half the sample rate.
            Instrument::Clarinet(_) => below(half_rate),
            // Below 4 kHz and 0.45 of the sample rate.
            Instrument::Cello(_) => below(cello::pitch_limit(self.sample_rate)),
            // From 1 Hz, finite, with a drawn rank's first partial below half
            // the sample rate.
            Instrument::Organ(organ) => {
                below(f64::INFINITY) && organ::sounds(organ.registration, hz, key, self.sample_rate)
            }
            // From 1 Hz, below 6 kHz and 0.45 of the rate it renders at.
            Instrument::Voice(_) => below(voice::pitch_limit(self.sample_rate)),
            // No pitch.
            Instrument::Claves(_) | Instrument::Metronome(_) => false,
        };
        if !renders {
            return Err(Error::InvalidPitch { hz, at });
        }
        Ok(())
    }

    /// Whether `run` can be rendered: each step in turn, a note's pitch,
    /// key, length, emphasis, phone and join, a rest's length, then the
    /// whole run's length. A slur needs a note of another pitch right before it.
    pub(super) fn check_run(&self, run: &Run) -> Result<(), Error> {
        let mut total = Micros(0);
        for (i, step) in run.steps.iter().enumerate() {
            let at = Some(i);
            let length = match step {
                Step::Note(note) => {
                    self.check_pitch(&run.instrument, note.hz, note.key, at)?;
                    check_key(note.key, at)?;
                    check_length(note.length, MAX_NOTE).map_err(|_| Error::InvalidLength {
                        length: note.length,
                        at,
                    })?;
                    check_step_emphasis(&run.instrument, note.emphasis, i)?;
                    if note.phone.is_some() && !run.instrument.supports(Capability::Phone) {
                        return Err(unsupported(&run.instrument, Capability::Phone));
                    }
                    match note.join {
                        Join::Slur if !run.instrument.supports(Capability::Slur) => {
                            return Err(unsupported(&run.instrument, Capability::Slur));
                        }
                        Join::Onset(Onset::Tongued { .. })
                            if !run.instrument.supports(Capability::Tongued) =>
                        {
                            return Err(unsupported(&run.instrument, Capability::Tongued));
                        }
                        Join::Onset(Onset::Tongued { attack_fraction })
                            if !(attack_fraction > 0.0 && attack_fraction <= 1.0) =>
                        {
                            return Err(Error::InvalidOnset {
                                attack_fraction,
                                at,
                            });
                        }
                        Join::Slur => {
                            let after =
                                i.checked_sub(1)
                                    .and_then(|before| match &run.steps[before] {
                                        Step::Note(before) => Some(before.hz),
                                        Step::Rest(_) => None,
                                    });
                            if after.is_none_or(|hz| hz == note.hz) {
                                return Err(unsupported(&run.instrument, Capability::Slur));
                            }
                        }
                        _ => {}
                    }
                    note.length
                }
                Step::Rest(length) => {
                    if length.0 <= 0 {
                        return Err(Error::InvalidLength {
                            length: *length,
                            at,
                        });
                    }
                    *length
                }
            };
            total = Micros(total.0.saturating_add(length.0));
        }
        if total > MAX_RUN {
            return Err(Error::InvalidLength {
                length: total,
                at: None,
            });
        }
        Ok(())
    }

    /// Whether the release of `note` can be rendered: its instrument has
    /// one, then the note as such.
    pub(super) fn check_release(&self, note: &Note) -> Result<(), Error> {
        if !note.instrument.supports(Capability::Release) {
            return Err(unsupported(&note.instrument, Capability::Release));
        }
        if let Instrument::Harpsichord(harpsichord) = &note.instrument {
            check_harpsichord(harpsichord)?;
        }
        self.check_note(note, MAX_NOTE)
    }

    /// Whether `sung` can sing `run`.
    pub(super) fn check_sung(&self, sung: &Voice, run: &Run) -> Result<(), Error> {
        voice::check(sung)?;
        voice::check_steps(sung, &run.steps)?;
        self.check_run(run)
    }

    /// Whether `note` can be rendered: its onset supported first, then its
    /// pitch, key, length, at most `longest`, onset and emphasis checked in
    /// that order.
    pub(super) fn check_note(&self, note: &Note, longest: Micros) -> Result<(), Error> {
        let tongued = match note.onset {
            Onset::Natural => None,
            Onset::Tongued { attack_fraction } => Some(attack_fraction),
        };
        if tongued.is_some() && !note.instrument.supports(Capability::Tongued) {
            return Err(unsupported(&note.instrument, Capability::Tongued));
        }
        self.check_pitch(&note.instrument, note.hz, note.key, None)?;
        check_key(note.key, None)?;
        check_length(note.length, longest)?;
        match tongued {
            Some(attack_fraction) if !(attack_fraction > 0.0 && attack_fraction <= 1.0) => {
                Err(Error::InvalidOnset {
                    attack_fraction,
                    at: None,
                })
            }
            _ => check_emphasis(&note.instrument, note.emphasis),
        }
    }
}

/// Whether a note alone on `instrument` can be played with `emphasis`: from
/// −1 to 1, and 0 on an instrument without it.
fn check_emphasis(instrument: &Instrument, emphasis: f64) -> Result<(), Error> {
    check_emphases(instrument, &[emphasis], 1).map_err(|error| match error {
        Error::InvalidEmphasis { .. } => Error::InvalidEmphasis { at: None },
        error => error,
    })
}

/// Whether the step at `at` of a run on `instrument` can be played with
/// `emphasis`, as [`check_emphasis`]; the guitar has none in runs yet.
fn check_step_emphasis(instrument: &Instrument, emphasis: f64, at: usize) -> Result<(), Error> {
    check_emphasis(instrument, emphasis).map_err(|error| match error {
        Error::InvalidEmphasis { .. } => Error::InvalidEmphasis { at: Some(at) },
        error => error,
    })?;
    if emphasis != 0.0 && matches!(instrument, Instrument::Guitar(_)) {
        return Err(unsupported(instrument, Capability::Emphasis));
    }
    Ok(())
}

/// Whether `emphases` are those of a chord of `notes` notes on
/// `instrument`: none, or one per note, each from −1 to 1; then whether the
/// instrument has them, if any is not 0.
pub(crate) fn check_emphases(
    instrument: &Instrument,
    emphases: &[f64],
    notes: usize,
) -> Result<(), Error> {
    if !emphases.is_empty() && emphases.len() != notes {
        return Err(Error::InvalidEmphasis { at: None });
    }
    if let Some(at) = emphases.iter().position(|e| !(-1.0..=1.0).contains(e)) {
        return Err(Error::InvalidEmphasis { at: Some(at) });
    }
    if emphases.iter().any(|&e| e != 0.0) && !instrument.supports(Capability::Emphasis) {
        return Err(unsupported(instrument, Capability::Emphasis));
    }
    Ok(())
}

/// Whether `key`, of the note or the run's step at `at`, is a MIDI note.
fn check_key(key: Option<u8>, at: Option<usize>) -> Result<(), Error> {
    match key {
        Some(key) if key > 127 => Err(Error::InvalidKey { key, at }),
        _ => Ok(()),
    }
}

/// Whether `flute`'s vibrato is a share from 0 to 1.
pub(crate) fn check_vibrato(vibrato: f64) -> Result<(), Error> {
    if !(0.0..=1.0).contains(&vibrato) {
        return Err(Error::InvalidVibrato { vibrato });
    }
    Ok(())
}

/// Whether `harpsichord` draws a stop.
pub(super) fn check_harpsichord(harpsichord: &Harpsichord) -> Result<(), Error> {
    if harpsichord.registration.is_empty() {
        return Err(Error::InvalidRegistration);
    }
    Ok(())
}

/// Whether `length` is above 0 and at most `longest`.
pub(crate) fn check_length(length: Micros, longest: Micros) -> Result<(), Error> {
    if length.0 <= 0 || length > longest {
        return Err(Error::InvalidLength { length, at: None });
    }
    Ok(())
}

pub(super) fn unsupported(instrument: &Instrument, what: Capability) -> Error {
    Error::Unsupported {
        instrument: instrument.kind(),
        what,
    }
}
