use core::fmt;
use std::sync::Arc;

use crate::error::DataSet;
use crate::error::Error;
use crate::instrument::{
    Capability, Closing, Flute, Guitar, Harpsichord, Instrument, OrganTouch, Piano, Voice,
};
use crate::instrument::{
    OrganStops, clarinet, claves, flute, guitar, harp, harpsichord, metronome, organ, piano,
    plain_tone, voice,
};
use crate::plan::{MIN_CLIP, coda, level_key};
use crate::sound::{Chord, Join, MAX_BOOST_DB, Note, Onset, Run, Sound, Spread, Step, Strength};
use crate::synth::fade_out;
use crate::synth::let_go::{Level, Levels};
use crate::time::{Micros, samples_for};

/// Measured data from data packages, compiled into them, so `'static`.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {
    /// The organ's stops, from `chiff-organ`; `None`: no organ.
    pub organ: Option<&'static OrganStops>,
}

impl Data {
    pub fn organ(self, stops: &'static OrganStops) -> Data {
        Data { organ: Some(stops) }
    }
}

/// One mono sound at note loudness: −16 LUFS over the loudest 400 ms it has
/// where held long enough (a shorter note is as loud as the start of that
/// one, so quieter where its instrument builds up slowly), peak at most 0.89
/// (−1 dBFS). A note, a chord and a run sound on past their length for the
/// instrument's release (`doc/concepts.md`, "A note's length"). A hit comes
/// at hit loudness instead ([`crate::Hit`]), as long as the instrument's
/// hit.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Samples {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    /// The sample where the sound is let go, its length: its release
    /// follows from there. In a run, where its last note is. 0 for a
    /// [`Sound::Release`], all the samples for a hit.
    pub held: usize,
}

/// How long [`Samples::cut`] fades out.
const CUT_FADE: Micros = Micros(20_000);

impl Samples {
    /// The sound without its release: ending where it is let go
    /// ([`Samples::held`]), faded out over the last 20 ms before (at most
    /// half of it), for a caller with room for its length alone.
    pub fn cut(mut self) -> Samples {
        self.samples.truncate(self.held);
        let over = samples_for(CUT_FADE, self.sample_rate) as usize;
        fade_out(&mut self.samples, over);
        self
    }
}

/// The longest a [`Sound::Release`] is on any instrument, and so the
/// longest a sound or a plan with [`crate::NoteEnd::Release`] sounds past
/// where its last note is let go.
pub const MAX_RELEASE: Micros = Micros(2_000_000);

/// The longest note: a longer one is refused ([`Error::InvalidLength`]).
pub const MAX_NOTE: Micros = Micros(60_000_000);

/// The longest a clip is rendered: the longest note and past it as long as
/// what follows needs.
pub(crate) const MAX_RENDER: Micros = Micros(62_000_000);

/// The longest run, all its steps together.
pub(crate) const MAX_RUN: Micros = Micros(60_000_000);

/// Renders sounds at one sample rate. Holds its work buffers, so rendering
/// takes `&mut self`; clone one per thread (cheap: the buffers are not
/// copied).
pub struct Renderer {
    sample_rate: u32,
    data: Data,
    scratch: Scratch,
    levels: Option<Arc<Levels>>,
}

/// The work buffers of a [`Renderer`].
#[derive(Default)]
pub(crate) struct Scratch {
    pub(crate) values: Vec<f64>,
    /// The level of the note rendered last; before a release, that of its
    /// note, where known.
    pub(crate) level: Option<Level>,
}

impl Clone for Renderer {
    fn clone(&self) -> Renderer {
        Renderer {
            sample_rate: self.sample_rate,
            data: self.data.clone(),
            scratch: Scratch::default(),
            levels: self.levels.clone(),
        }
    }
}

/// Equal in sample rate and data; the work buffers do not count.
impl PartialEq for Renderer {
    fn eq(&self, other: &Renderer) -> bool {
        self.sample_rate == other.sample_rate && self.data == other.data
    }
}

impl fmt::Debug for Renderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Renderer")
            .field("sample_rate", &self.sample_rate)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

impl Renderer {
    /// A renderer at `sample_rate`, 8 000 to 192 000 Hz.
    pub fn new(sample_rate: u32) -> Result<Renderer, Error> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(Error::InvalidSampleRate(sample_rate));
        }
        Ok(Renderer {
            sample_rate,
            data: Data::default(),
            scratch: Scratch::default(),
            levels: None,
        })
    }

    pub fn with_data(self, data: Data) -> Renderer {
        Renderer { data, ..self }
    }

    /// Takes the levels of releases from `levels` where they are there,
    /// and keeps there those it finds: the samples are the same.
    pub(crate) fn with_levels(self, levels: Arc<Levels>) -> Renderer {
        Renderer {
            levels: Some(levels),
            ..self
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// What `render` gives, the level of `sound` in the scratch before
    /// where known, and kept after.
    pub(crate) fn levelled<T>(
        &mut self,
        sound: &Sound,
        render: impl FnOnce(&mut Renderer) -> T,
    ) -> T {
        let known = self
            .levels
            .clone()
            .map(|levels| (level_key(sound, self.sample_rate), levels));
        self.scratch.level = known.as_ref().and_then(|(key, levels)| levels.get(key));
        let rendered = render(self);
        if let (Some((key, levels)), Some(level)) = (known, self.scratch.level.take()) {
            levels.keep(key, level);
        }
        rendered
    }

    pub(crate) fn scratch(&mut self) -> &mut Scratch {
        &mut self.scratch
    }

    /// The work buffer loudness is measured in.
    pub(crate) fn weighted(&mut self) -> &mut Vec<f64> {
        &mut self.scratch.values
    }

    pub fn render(&mut self, sound: &Sound) -> Result<Samples, Error> {
        let mut samples = Vec::new();
        let held = self.append(sound, &mut samples)?;
        Ok(Samples {
            sample_rate: self.sample_rate,
            samples,
            held,
        })
    }

    /// The start alone of `note`, tongued on the flute or the clarinet,
    /// cut at its length with no release, as a run renders it before it
    /// goes on as the note of its own attack.
    pub(crate) fn render_start(&mut self, note: &Note) -> Result<Samples, Error> {
        self.check_note(note, MAX_RENDER)?;
        let share = match note.onset {
            Onset::Tongued { attack_fraction } => attack_fraction,
            Onset::Natural => 1.0,
        };
        let mut samples = Vec::new();
        match note.instrument {
            Instrument::Flute(ref flute) => {
                check_flute(flute)?;
                flute::render_note(
                    note.hz,
                    note.length,
                    flute,
                    share,
                    true,
                    note.seed as i64,
                    self.sample_rate,
                    &mut self.scratch,
                    &mut samples,
                );
            }
            Instrument::Clarinet(ref clarinet) => {
                clarinet::render_note(
                    note.hz,
                    note.length,
                    clarinet.sound,
                    share,
                    true,
                    note.seed as i64,
                    self.sample_rate,
                    &mut self.scratch,
                    &mut samples,
                );
            }
            _ => return Err(unsupported(&note.instrument, Capability::Tongued)),
        }
        Ok(Samples {
            sample_rate: self.sample_rate,
            held: samples.len(),
            samples,
        })
    }

    /// Appends the sound to `out`; returns how many samples it appended.
    /// On error, `out` is as before.
    pub fn render_into(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error> {
        let start = out.len();
        self.append(sound, out)?;
        Ok(out.len() - start)
    }

    /// Appends the sound to `out`; returns the sample of it where it is let
    /// go. On error, `out` is as before.
    fn append(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error> {
        let start = out.len();
        match sound {
            Sound::Note(note) => {
                self.check(sound)?;
                self.append_let_go(sound, note.length, out)
            }
            Sound::Chord(chord) => {
                self.check(sound)?;
                self.append_let_go(sound, chord.length, out)
            }
            Sound::Release(note) => {
                self.check(sound)?;
                match note.instrument.kind().closing() {
                    Some(Closing::Apart) => {
                        self.render_clip_into(sound, out)?;
                    }
                    _ => {
                        let sound = Sound::Note(note.clone());
                        let held = self.append_let_go(&sound, note.length, out)?;
                        out.drain(start..start + held);
                    }
                }
                Ok(0)
            }
            Sound::Run(run) => {
                match &run.instrument {
                    Instrument::Voice(sung) => {
                        self.check_sung(sung, run)?;
                        voice::render_run(
                            &run.steps,
                            sung,
                            true,
                            run.seed as i64,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        );
                    }
                    _ => {
                        self.render_clip_into(sound, out)?;
                    }
                }
                let held = samples_for(last_end(&run.steps), self.sample_rate) as usize;
                Ok(held.min(out.len() - start))
            }
            Sound::Hit(_) => self.render_clip_into(sound, out),
        }
    }

    /// Appends `sound`, a note or a chord, checked, `length` long: held for
    /// it, then let go. Returns how many samples it is held; one held for
    /// none is silent.
    fn append_let_go(
        &mut self,
        sound: &Sound,
        length: Micros,
        out: &mut Vec<f32>,
    ) -> Result<usize, Error> {
        let start = out.len();
        let rate = self.sample_rate;
        let held = samples_for(length, rate) as usize;
        let kind = sound.instrument().kind();
        let Some(closing) = kind.closing().filter(|_| held > 0) else {
            return Ok(0);
        };
        // The release takes the level found for the note.
        let own = self.levels.is_none();
        self.levels.get_or_insert_default();
        let rendered = self.append_closing(sound, length, held, closing, out);
        if own {
            self.levels = None;
        }
        if rendered.is_err() {
            out.truncate(start);
        }
        rendered.map(|()| held)
    }

    /// As [`Renderer::append_let_go`], `held` samples, then `closing`.
    fn append_closing(
        &mut self,
        sound: &Sound,
        length: Micros,
        held: usize,
        closing: Closing,
        out: &mut Vec<f32>,
    ) -> Result<(), Error> {
        let start = out.len();
        let rate = self.sample_rate;
        let kind = sound.instrument().kind();
        match closing {
            // Up to where it is let go as rendered for longer, its release
            // from there.
            Closing::Apart => {
                let rendered = Micros(length.0 + coda(kind).0).max(MIN_CLIP);
                match sound {
                    Sound::Chord(chord) => {
                        let chord = Chord {
                            length: rendered,
                            ..chord.clone()
                        };
                        let whole = Sound::Chord(chord);
                        self.render_clip_into(&whole, out)?;
                        out.truncate(start + held);
                        if let Sound::Chord(chord) = &whole {
                            out.extend(self.render_keys_let_go(chord, held)?);
                        }
                    }
                    _ => {
                        self.render_clip_into(&lasting(sound, rendered), out)?;
                        out.truncate(start + held);
                        if let Sound::Note(note) = sound {
                            self.render_clip_into(&Sound::Release(note.clone()), out)?;
                        }
                    }
                }
            }
            // Its model fades out at the end of its length: that end moved
            // to where the release ends.
            Closing::Own(over) => {
                let mut longer = lasting(sound, Micros(length.0 + over.0));
                if let Sound::Note(Note {
                    instrument: Instrument::Voice(voice),
                    ..
                }) = &mut longer
                {
                    voice.approach_for.get_or_insert(length);
                }
                self.render_clip_into(&longer, out)?;
            }
            // Cut from a longer render, whose level does not hang on it.
            Closing::Cut(over) => {
                let ends = Micros(length.0 + over.0);
                let rendered = Micros(ends.0 + coda(kind).0);
                self.render_clip_into(&lasting(sound, rendered), out)?;
                let ends = samples_for(ends, rate) as usize;
                out.truncate(start + ends);
                fade_out(&mut out[start..], ends - held);
            }
        }
        Ok(())
    }

    /// As [`Renderer::render_into`], but a note, a chord or a voice's line as
    /// its model renders it for its length, ending there, as clips are
    /// ([`crate::Clip`]): the mixing of a plan lets them go.
    pub(crate) fn render_clip_into(
        &mut self,
        sound: &Sound,
        out: &mut Vec<f32>,
    ) -> Result<usize, Error> {
        let levelled = match sound {
            Sound::Release(_) => true,
            // Shorter, its level is its own.
            Sound::Note(note) => {
                note.length >= MIN_CLIP && note.instrument.kind().closing() == Some(Closing::Apart)
            }
            Sound::Chord(chord) => chord.instrument.kind().closing() == Some(Closing::Apart),
            _ => false,
        };
        if levelled {
            self.levelled(sound, |renderer| renderer.render_sound(sound, out))
        } else {
            self.render_sound(sound, out)
        }
    }

    fn render_sound(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error> {
        match sound {
            Sound::Note(note) => match note.instrument {
                Instrument::PlainTone(_) => {
                    self.check_note(note, MAX_RENDER)?;
                    Ok(plain_tone::render(
                        note.hz,
                        note.length,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Piano(ref instrument) => {
                    self.check_note(note, MAX_RENDER)?;
                    let key = piano_key(instrument, note);
                    Ok(key.render(note.length, self.sample_rate, &mut self.scratch, out))
                }
                Instrument::Harp(ref instrument) => {
                    self.check_note(note, MAX_RENDER)?;
                    Ok(harp::render_note(
                        instrument,
                        note.hz,
                        note.length,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Flute(_) | Instrument::Clarinet(_) => {
                    self.render_wind_note(note, false, out)
                }
                Instrument::Guitar(ref instrument) => {
                    self.check_note(note, MAX_RENDER)?;
                    let alone = guitar_note(instrument, note);
                    Ok(alone.render(note.length, self.sample_rate, &mut self.scratch, out))
                }
                Instrument::Harpsichord(ref instrument) => {
                    check_harpsichord(instrument)?;
                    self.check_note(note, MAX_RENDER)?;
                    Ok(harpsichord::render_note(
                        instrument.registration,
                        note.hz,
                        note.length,
                        note.seed,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Organ(organ) => {
                    let stops = self.organ_stops(organ)?;
                    self.check_note(note, MAX_RENDER)?;
                    Ok(organ::render_note(
                        stops,
                        organ.registration,
                        note.hz,
                        organ::key_of(note.hz, note.key),
                        note.length,
                        note.seed as i64,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Voice(ref sung) => {
                    voice::check(sung)?;
                    self.check_note(note, MAX_RENDER)?;
                    Ok(voice::render_note(
                        note.hz,
                        note.length,
                        sung,
                        note.seed as i64,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Claves(_) | Instrument::Metronome(_) => {
                    Err(unsupported(&note.instrument, Capability::Note))
                }
            },
            Sound::Run(run) => match run.instrument {
                Instrument::Organ(organ) => {
                    let stops = self.organ_stops(organ)?;
                    if organ.touch == OrganTouch::Articulated {
                        return Err(unsupported(&run.instrument, Capability::Run));
                    }
                    self.check_run(run)?;
                    Ok(organ::run::render(
                        stops,
                        organ.registration,
                        organ.touch,
                        &run.steps,
                        run.seed as i64,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Flute(ref flute) => {
                    check_flute(flute)?;
                    self.check_run(run)?;
                    Ok(flute::run::render(
                        &run.steps,
                        flute,
                        run.seed as i64,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Voice(ref sung) => {
                    self.check_sung(sung, run)?;
                    Ok(voice::render_run(
                        &run.steps,
                        sung,
                        false,
                        run.seed as i64,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Clarinet(ref clarinet) => {
                    self.check_run(run)?;
                    Ok(clarinet::run::render(
                        &run.steps,
                        clarinet.sound,
                        run.seed as i64,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                _ => Err(unsupported(&run.instrument, Capability::Run)),
            },
            Sound::Chord(chord) => match chord.instrument {
                Instrument::Harp(ref instrument) => {
                    let starts = self.check_chord(chord, MAX_RENDER)?;
                    Ok(harp::render_chord(
                        instrument,
                        chord,
                        &starts,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Guitar(ref instrument) => {
                    let starts = self.check_chord(chord, MAX_RENDER)?;
                    Ok(guitar::render_chord(
                        instrument,
                        chord,
                        &starts,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Piano(_) | Instrument::Harpsichord(_) => {
                    if let Instrument::Harpsichord(instrument) = &chord.instrument {
                        check_harpsichord(instrument)?;
                    }
                    let starts = self.check_chord(chord, MAX_RENDER)?;
                    self.render_keys(chord, &starts, out)
                }
                Instrument::Organ(organ) => {
                    self.organ_stops(organ)?;
                    let starts = self.check_chord(chord, MAX_RENDER)?;
                    self.render_keys(chord, &starts, out)
                }
                _ => Err(unsupported(&chord.instrument, Capability::Chord)),
            },
            Sound::Release(note) => {
                self.check_release(note)?;
                match note.instrument {
                    Instrument::Guitar(ref instrument) => {
                        let alone = guitar_note(instrument, note);
                        let rate = self.sample_rate;
                        Ok(alone.let_go(note.length, rate, &mut self.scratch, out))
                    }
                    Instrument::Harp(ref instrument) => Ok(harp::let_go(
                        instrument,
                        note.hz,
                        note.length,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    )),
                    Instrument::Piano(ref instrument) => {
                        let key = piano_key(instrument, note);
                        let rate = self.sample_rate;
                        Ok(key.let_go(note.length, rate, &mut self.scratch, out))
                    }
                    Instrument::Harpsichord(ref instrument) => Ok(harpsichord::release::render(
                        instrument.registration,
                        note.hz,
                        note.length,
                        note.seed,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    )),
                    _ => Err(unsupported(&note.instrument, Capability::Release)),
                }
            }
            Sound::Hit(hit) => {
                let accented = hit.strength == Strength::Accented;
                match hit.instrument {
                    Instrument::Claves(_) => Ok(claves::render(
                        accented,
                        hit.seed,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    )),
                    Instrument::Metronome(_) => Ok(metronome::render(
                        accented,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    )),
                    Instrument::Organ(organ) => {
                        self.organ_stops(organ)?;
                        Err(unsupported(&hit.instrument, Capability::Hit))
                    }
                    _ => Err(unsupported(&hit.instrument, Capability::Hit)),
                }
            }
        }
    }

    /// Renders only the start of `note`, a flute's or a clarinet's, as a
    /// run keeps a tongued note that goes on: made as the start of a
    /// longer note and cut at its length, with no release and no tail;
    /// other instruments are `Unsupported` as tongued. For Tontreffer's
    /// cache of such starts; outside semver, it may change in any
    /// release.
    #[doc(hidden)]
    pub fn __render_start(&mut self, note: &Note) -> Result<Samples, Error> {
        let mut samples = Vec::new();
        self.render_wind_note(note, true, &mut samples)?;
        Ok(Samples {
            sample_rate: self.sample_rate,
            held: samples.len(),
            samples,
        })
    }

    /// The organ's stops, if given, for a registration of any stops.
    fn organ_stops(&self, organ: crate::instrument::Organ) -> Result<&'static OrganStops, Error> {
        let stops = self.data.organ.ok_or(Error::MissingData(DataSet::Organ))?;
        if organ.registration.is_empty() {
            return Err(Error::InvalidRegistration);
        }
        Ok(stops)
    }

    /// Appends the flute's or the clarinet's `note`, with `start_only` as
    /// the start of a longer note, cut at its length with no release or
    /// tail; other instruments are `Unsupported` as tongued.
    fn render_wind_note(
        &mut self,
        note: &Note,
        start_only: bool,
        out: &mut Vec<f32>,
    ) -> Result<usize, Error> {
        let share = match note.onset {
            Onset::Tongued { attack_fraction } => attack_fraction,
            _ => 1.0,
        };
        match note.instrument {
            Instrument::Flute(ref flute) => {
                check_flute(flute)?;
                self.check_note(note, MAX_RENDER)?;
                Ok(flute::render_note(
                    note.hz,
                    note.length,
                    flute,
                    share,
                    start_only,
                    note.seed as i64,
                    self.sample_rate,
                    &mut self.scratch,
                    out,
                ))
            }
            Instrument::Clarinet(ref clarinet) => {
                self.check_note(note, MAX_RENDER)?;
                Ok(clarinet::render_note(
                    note.hz,
                    note.length,
                    clarinet.sound,
                    share,
                    start_only,
                    note.seed as i64,
                    self.sample_rate,
                    &mut self.scratch,
                    out,
                ))
            }
            _ => Err(unsupported(&note.instrument, Capability::Tongued)),
        }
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
                    Instrument::Flute(flute) => check_flute(flute)?,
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
            Instrument::Harp(harp) => harp::renders(harp, hz, self.sample_rate),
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
    /// key, length, phone and join, a rest's length, then the whole run's
    /// length. A slur needs a note of another pitch right before it.
    fn check_run(&self, run: &Run) -> Result<(), Error> {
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
    fn check_release(&self, note: &Note) -> Result<(), Error> {
        if !note.instrument.supports(Capability::Release) {
            return Err(unsupported(&note.instrument, Capability::Release));
        }
        if let Instrument::Harpsichord(harpsichord) = &note.instrument {
            check_harpsichord(harpsichord)?;
        }
        self.check_note(note, MAX_NOTE)
    }

    /// Whether `sung` can sing `run`.
    fn check_sung(&self, sung: &Voice, run: &Run) -> Result<(), Error> {
        voice::check(sung)?;
        voice::check_steps(sung, &run.steps)?;
        self.check_run(run)
    }

    /// Whether `note` can be rendered: its onset supported first, then its
    /// pitch, key, length, at most `longest`, onset and emphasis checked in
    /// that order.
    fn check_note(&self, note: &Note, longest: Micros) -> Result<(), Error> {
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

fn guitar_note<'a>(guitar: &'a Guitar, note: &Note) -> guitar::Alone<'a> {
    guitar::Alone {
        guitar,
        hz: note.hz,
        emphasis: note.emphasis,
        seed: note.seed,
    }
}

fn piano_key<'a>(piano: &'a Piano, note: &Note) -> piano::Key<'a> {
    piano::Key {
        piano,
        hz: note.hz,
        emphasis: note.emphasis,
        seed: note.seed,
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
pub(crate) fn check_flute(flute: &Flute) -> Result<(), Error> {
    if !(0.0..=1.0).contains(&flute.vibrato) {
        return Err(Error::InvalidVibrato {
            vibrato: flute.vibrato,
        });
    }
    Ok(())
}

/// Whether `harpsichord` draws a stop.
fn check_harpsichord(harpsichord: &Harpsichord) -> Result<(), Error> {
    if harpsichord.registration.is_empty() {
        return Err(Error::InvalidRegistration);
    }
    Ok(())
}

/// `sound`, a note or a chord, `length` long.
fn lasting(sound: &Sound, length: Micros) -> Sound {
    match sound.clone() {
        Sound::Note(note) => Sound::Note(Note { length, ..note }),
        Sound::Chord(chord) => Sound::Chord(Chord { length, ..chord }),
        sound => sound,
    }
}

/// Where the last note of `steps` ends.
fn last_end(steps: &[Step]) -> Micros {
    let (mut at, mut last) = (0, 0);
    for step in steps {
        match step {
            Step::Note(note) => {
                at += note.length.0;
                last = at;
            }
            Step::Rest(length) => at += length.0,
        }
    }
    Micros(last)
}

/// Whether `length` is above 0 and at most `longest`.
pub(crate) fn check_length(length: Micros, longest: Micros) -> Result<(), Error> {
    if length.0 <= 0 || length > longest {
        return Err(Error::InvalidLength { length, at: None });
    }
    Ok(())
}

fn unsupported(instrument: &Instrument, what: Capability) -> Error {
    Error::Unsupported {
        instrument: instrument.kind(),
        what,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{
        Clarinet, Claves, Guitar, Harp, Harpsichord, InstrumentKind, Metronome, PlainTone, Singer,
        Voice,
    };
    use crate::sound::{Accent, Direction, Hit};

    /// The largest f64 below 1.0.
    const BELOW_ONE: f64 = 1.0 - f64::EPSILON / 2.0;

    #[test]
    fn checks_the_rate() {
        assert_eq!(Renderer::new(7_999), Err(Error::InvalidSampleRate(7_999)));
        assert_eq!(
            Renderer::new(192_001),
            Err(Error::InvalidSampleRate(192_001))
        );
        assert_eq!(Renderer::new(8_000).map(|r| r.sample_rate()), Ok(8_000));
        assert_eq!(Renderer::new(192_000).map(|r| r.sample_rate()), Ok(192_000));
    }

    #[test]
    fn leaves_out_as_it_was_on_error() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let mut out = vec![0.5];
        let piano = Instrument::Piano(Piano::default());
        let plain_tone = Instrument::PlainTone(PlainTone::default());
        let note = |hz, micros| Sound::Note(Note::new(plain_tone.clone(), hz, Micros(micros)));
        let unsupported = |instrument, what| Error::Unsupported { instrument, what };
        let harp = || Instrument::Harp(Harp::default());
        let claves = || Instrument::Claves(Claves::default());
        let chord = |hz: &[f64], length| Sound::Chord(Chord::new(harp(), hz.to_vec(), length));
        let offsets = |ms: &[i64]| {
            let offsets = ms.iter().map(|&m| Micros(m * 1000)).collect();
            Sound::Chord(
                Chord::new(harp(), vec![220.0, 330.0, 440.0], Micros(50_000))
                    .spread(Spread::Offsets(offsets)),
            )
        };
        let rolled = |hz: &[f64], direction, micros| {
            Sound::Chord(Chord::new(harp(), hz.to_vec(), Micros(micros)).direction(direction))
        };
        let broken = |hz: &[f64], micros| {
            Sound::Chord(
                Chord::new(harp(), hz.to_vec(), Micros(micros))
                    .accent(Accent::new(5, 0.0))
                    .spread(Spread::Offsets(vec![Micros(-1)])),
            )
        };
        let boosted = |boost_db| {
            Sound::Chord(
                Chord::new(harp(), vec![220.0], Micros(1000))
                    .accent(Accent::new(0, boost_db))
                    .spread(Spread::Offsets(vec![Micros(-1)])),
            )
        };
        let invalid_boost = |boost_db| Error::InvalidBoost { boost_db };
        let invalid_pitch = |hz| Error::InvalidPitch { hz, at: None };
        let invalid_length = |micros| Error::InvalidLength {
            length: Micros(micros),
            at: None,
        };
        let cases = [
            (
                Sound::Note(Note::new(plain_tone.clone(), 440.0, Micros(0)).key(255)),
                Error::InvalidKey { key: 255, at: None },
            ),
            (
                Sound::Run(Run::new(piano, vec![Step::note(440.0, Micros(1000))])),
                unsupported(InstrumentKind::Piano, Capability::Run),
            ),
            (
                Sound::Run(Run::new(
                    Instrument::Organ(crate::Organ::default().touch(OrganTouch::Articulated)),
                    vec![Step::note(440.0, Micros(1000))],
                )),
                Error::MissingData(DataSet::Organ),
            ),
            (
                Sound::Chord(Chord::new(plain_tone.clone(), vec![440.0], Micros(1000))),
                unsupported(InstrumentKind::PlainTone, Capability::Chord),
            ),
            (
                Sound::Note(
                    Note::new(plain_tone.clone(), -1.0, Micros(0)).onset(Onset::Tongued {
                        attack_fraction: 1.0,
                    }),
                ),
                unsupported(InstrumentKind::PlainTone, Capability::Tongued),
            ),
            (note(0.0, 1000), invalid_pitch(0.0)),
            (note(-0.0, 1000), invalid_pitch(-0.0)),
            (note(-440.0, 1000), invalid_pitch(-440.0)),
            (note(1e-307, 1000), invalid_pitch(1e-307)),
            (note(f64::INFINITY, 1000), invalid_pitch(f64::INFINITY)),
            (
                note(f64::NEG_INFINITY, 1000),
                invalid_pitch(f64::NEG_INFINITY),
            ),
            (note(24_000.0, 1000), invalid_pitch(24_000.0)),
            (note(440.0, 0), invalid_length(0)),
            (note(440.0, 60_000_001), invalid_length(60_000_001)),
            (
                chord(&[220.0, 24_000.0, 0.0], Micros(1000)),
                Error::InvalidPitch {
                    hz: 24_000.0,
                    at: Some(1),
                },
            ),
            (
                chord(&[220.0], Micros(60_000_001)),
                invalid_length(60_000_001),
            ),
            (
                Sound::Chord(
                    Chord::new(harp(), vec![220.0, 330.0], Micros(1000))
                        .accent(Accent::new(2, 0.0)),
                ),
                Error::AccentOutOfRange { index: 2, notes: 2 },
            ),
            (boosted(f64::NEG_INFINITY), invalid_boost(f64::NEG_INFINITY)),
            (
                boosted(f64::next_up(MAX_BOOST_DB)),
                invalid_boost(f64::next_up(MAX_BOOST_DB)),
            ),
            (boosted(MAX_BOOST_DB), Error::InvalidSpread { at: Some(0) }),
            (boosted(-f64::MAX), Error::InvalidSpread { at: Some(0) }),
            (offsets(&[0]), Error::InvalidSpread { at: None }),
            (offsets(&[0, -1, -2]), Error::InvalidSpread { at: Some(1) }),
            (offsets(&[0, 50, 2]), Error::InvalidSpread { at: Some(1) }),
            (offsets(&[10, 20, 30]), Error::InvalidSpread { at: None }),
            (
                rolled(&[440.0, 220.0, 330.0], Direction::Rising, 67_000),
                Error::InvalidSpread { at: Some(0) },
            ),
            (
                rolled(&[440.0, 220.0, 330.0], Direction::Falling, 39_000),
                Error::InvalidSpread { at: Some(1) },
            ),
            (
                rolled(
                    &[130.8, 146.8, 164.8, 174.6, 196.0, 220.0],
                    Direction::Rising,
                    100_000,
                ),
                Error::InvalidSpread { at: Some(3) },
            ),
            (
                Sound::Note(
                    Note::new(harp(), 440.0, Micros(1000)).onset(Onset::Tongued {
                        attack_fraction: 0.5,
                    }),
                ),
                unsupported(InstrumentKind::Harp, Capability::Tongued),
            ),
            (
                Sound::Run(Run::new(harp(), vec![Step::note(440.0, Micros(1000))])),
                unsupported(InstrumentKind::Harp, Capability::Run),
            ),
            (
                broken(&[220.0, -1.0], 0),
                Error::InvalidPitch {
                    hz: -1.0,
                    at: Some(1),
                },
            ),
            (broken(&[220.0], 0), invalid_length(0)),
            (broken(&[220.0], -1), invalid_length(-1)),
            (
                broken(&[220.0], 1000),
                Error::AccentOutOfRange { index: 5, notes: 1 },
            ),
            (broken(&[], 0), invalid_length(0)),
            (
                broken(&[], 1000),
                Error::AccentOutOfRange { index: 5, notes: 0 },
            ),
            (
                Sound::Chord(
                    Chord::new(harp(), vec![], Micros(1000)).spread(Spread::Offsets(vec![])),
                ),
                Error::InvalidSpread { at: None },
            ),
            (
                Sound::Run(Run::new(harp(), vec![Step::rest(Micros(1000))])),
                unsupported(InstrumentKind::Harp, Capability::Run),
            ),
            (
                Sound::Hit(Hit::new(Instrument::Piano(Piano::default()))),
                unsupported(InstrumentKind::Piano, Capability::Hit),
            ),
            (
                Sound::Note(Note::new(claves(), -1.0, Micros(0))),
                unsupported(InstrumentKind::Claves, Capability::Note),
            ),
            (
                Sound::Chord(Chord::new(claves(), vec![], Micros(1000))),
                unsupported(InstrumentKind::Claves, Capability::Chord),
            ),
            (
                Sound::Run(Run::new(
                    Instrument::Metronome(Metronome::default()),
                    vec![],
                )),
                unsupported(InstrumentKind::Metronome, Capability::Run),
            ),
        ];
        let run =
            |steps: Vec<Step>| Sound::Run(Run::new(Instrument::Flute(Flute::default()), steps));
        let step = |hz, ms| Step::note(hz, Micros::from_millis(ms));
        let slur = |hz, ms| Step::joined(hz, Micros::from_millis(ms), Join::Slur);
        let tongued = |attack_fraction| {
            Step::joined(
                440.0,
                Micros(1000),
                Join::Onset(Onset::Tongued { attack_fraction }),
            )
        };
        let at = |micros, at| Error::InvalidLength {
            length: Micros(micros),
            at,
        };
        let slur_unsupported = unsupported(InstrumentKind::Flute, Capability::Slur);
        let vibrating = |vibrato| Instrument::Flute(Flute::default().vibrato(vibrato));
        let invalid_vibrato = |vibrato| Error::InvalidVibrato { vibrato };
        let runs = [
            (
                Sound::Note(Note::new(vibrating(-0.1), -1.0, Micros(0))),
                invalid_vibrato(-0.1),
            ),
            (
                Sound::Note(Note::new(vibrating(1.1), 440.0, Micros(1000))),
                invalid_vibrato(1.1),
            ),
            (
                Sound::Run(Run::new(vibrating(f64::INFINITY), vec![step(-1.0, 10)])),
                invalid_vibrato(f64::INFINITY),
            ),
            (
                run(vec![step(440.0, 10), step(24_000.0, 10)]),
                Error::InvalidPitch {
                    hz: 24_000.0,
                    at: Some(1),
                },
            ),
            (run(vec![step(440.0, 10), step(330.0, 0)]), at(0, Some(1))),
            (
                run(vec![step(440.0, 10), step(330.0, 0).key(128)]),
                Error::InvalidKey {
                    key: 128,
                    at: Some(1),
                },
            ),
            (
                run(vec![step(440.0, 60_001), step(330.0, 0)]),
                at(60_001_000, Some(0)),
            ),
            (
                run(vec![step(440.0, 10), Step::rest(Micros(-1))]),
                at(-1, Some(1)),
            ),
            (
                run(vec![step(440.0, 10), tongued(0.0)]),
                Error::InvalidOnset {
                    attack_fraction: 0.0,
                    at: Some(1),
                },
            ),
            (run(vec![slur(440.0, 10)]), slur_unsupported.clone()),
            (
                run(vec![
                    step(440.0, 10),
                    Step::rest(Micros(1)),
                    slur(330.0, 10),
                ]),
                slur_unsupported.clone(),
            ),
            (
                run(vec![step(440.0, 10), slur(440.0, 10)]),
                slur_unsupported,
            ),
            (
                run(vec![
                    step(440.0, 20_000),
                    step(330.0, 20_000),
                    step(440.0, 20_000),
                    Step::rest(Micros(1)),
                ]),
                at(60_000_001, None),
            ),
        ];
        for (sound, error) in cases.into_iter().chain(runs) {
            assert_eq!(renderer.render_into(&sound, &mut out), Err(error));
        }
        assert!(matches!(
            renderer.render_into(&note(f64::NAN, 1000), &mut out),
            Err(Error::InvalidPitch { hz, at: None }) if hz.is_nan()
        ));
        assert!(matches!(
            renderer.render_into(
                &Sound::Note(Note::new(vibrating(f64::NAN), 440.0, Micros(1000))),
                &mut out
            ),
            Err(Error::InvalidVibrato { vibrato }) if vibrato.is_nan()
        ));
        assert!(matches!(
            renderer.render_into(&boosted(f64::NAN), &mut out),
            Err(Error::InvalidBoost { boost_db }) if boost_db.is_nan()
        ));
        assert!(matches!(
            renderer.render_into(&chord(&[220.0, f64::NAN], Micros(1000)), &mut out),
            Err(Error::InvalidPitch { hz, at: Some(1) }) if hz.is_nan()
        ));
        assert_eq!(out, [0.5]);
    }

    #[test]
    fn renders_the_start_of_a_wind_note_only() {
        let mut renderer = Renderer::new(24_000).unwrap();
        let tongued = Onset::Tongued {
            attack_fraction: 0.5,
        };
        let rms = |samples: &[f32]| {
            let power: f64 = samples.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
            (power / samples.len() as f64).sqrt()
        };
        let flute = Instrument::Flute(Flute::default());
        let clarinet = Instrument::Clarinet(crate::instrument::Clarinet::default());
        for (instrument, millis) in [
            (&flute, 600),
            (&clarinet, 600),
            (&flute, 1500),
            (&clarinet, 2000),
        ] {
            let note = Note::new(instrument.clone(), 440.0, Micros::from_millis(millis))
                .seed(3)
                .onset(tongued);
            let start = renderer.__render_start(&note).unwrap().samples;
            let whole = renderer.render(&Sound::Note(note.clone())).unwrap().samples;
            let length = 24 * millis as usize;
            assert_eq!(start.len(), length, "{note:?}");
            // As the note let go later starts, but for the last millisecond:
            // there the breath does not follow the tone any more.
            let same = start.iter().zip(&whole).take_while(|(a, b)| a == b).count();
            assert!(same > length - 24, "{note:?}: {same}");
            let (before, end) = (&start[length - 2400..length - 2160], &start[length - 240..]);
            assert!(rms(end) > 0.5 * rms(before), "{note:?}");
            let none = Note {
                length: Micros(1),
                ..note
            };
            assert_eq!(
                renderer.__render_start(&none).unwrap().samples,
                [],
                "{none:?}"
            );
        }
        let piano = Note::new(Instrument::Piano(Piano::default()), 440.0, Micros(1));
        assert_eq!(
            renderer.__render_start(&piano),
            Err(Error::Unsupported {
                instrument: InstrumentKind::Piano,
                what: Capability::Tongued,
            })
        );
    }

    #[test]
    fn renders_from_one_hz() {
        let plain_tone = Instrument::PlainTone(PlainTone::default());
        let note = |hz| Sound::Note(Note::new(plain_tone.clone(), hz, Micros(1000)));
        let mut renderer = Renderer::new(48_000).unwrap();
        let lowest = renderer.render(&note(1.0)).unwrap().samples;
        assert_eq!(lowest.len(), 48 + 960);
        assert!(lowest.iter().all(|s| s.is_finite()));
        assert_eq!(
            renderer.render(&note(BELOW_ONE)),
            Err(Error::InvalidPitch {
                hz: BELOW_ONE,
                at: None
            })
        );
    }

    #[test]
    fn appends() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let note = Sound::Note(Note::new(
            Instrument::PlainTone(PlainTone::default()),
            23_999.0,
            Micros(20_000_000),
        ));
        let alone = renderer.render(&note).unwrap();
        assert_eq!((alone.sample_rate, alone.held), (48_000, 960_000));
        assert_eq!(alone.samples.len(), 960_960);
        let mut out = vec![0.5];
        assert_eq!(renderer.clone().render_into(&note, &mut out), Ok(960_960));
        assert_eq!(out[0], 0.5);
        assert_eq!(out[1..], alone.samples);
    }

    #[test]
    fn holds_a_note_for_a_minute() {
        let mut renderer = Renderer::new(8000).unwrap();
        let minute = Micros(60_000_000);
        for instrument in [
            Instrument::PlainTone(PlainTone::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::Voice(Voice::new(Singer::male())),
        ] {
            let kind = instrument.kind();
            let note = Sound::Note(Note::new(instrument.clone(), 220.0, minute));
            let samples = renderer.render(&note).unwrap().samples;
            assert!(samples.len() >= 480_000, "{kind:?}");
            let level = |second: usize| {
                let of = &samples[second * 8000..(second + 2) * 8000];
                (of.iter().map(|s| s * s).sum::<f32>() / 16_000.0).sqrt()
            };
            let share = level(56) / level(4);
            assert!((0.8..1.25).contains(&share), "{kind:?} {share}");
            if instrument.supports(Capability::Run) {
                let run = Run::new(instrument, vec![Step::note(220.0, minute)]);
                assert!(renderer.render(&Sound::Run(run)).is_ok(), "{kind:?}");
            }
        }
    }

    #[test]
    fn renders_again_as_new() {
        let plain_tone = || Instrument::PlainTone(PlainTone::default());
        let harp = || Instrument::Harp(Harp::default());
        let long = Sound::Note(Note::new(plain_tone(), 220.0, Micros(500_000)));
        let short = Sound::Note(Note::new(plain_tone(), 440.0, Micros(30_000)).seed(7));
        let chord = Sound::Chord(
            Chord::new(harp(), vec![220.0, 330.0], Micros(450_000)).accent(Accent::new(1, 3.0)),
        );
        let plucked = Sound::Note(Note::new(harp(), 440.0, Micros(30_000)));
        let run = Sound::Run(
            Run::new(
                Instrument::Flute(Flute::default()),
                vec![
                    Step::note(440.0, Micros(100_000)),
                    Step::note(494.0, Micros(100_000)),
                ],
            )
            .seed(3),
        );
        let hit = Sound::Hit(Hit::new(Instrument::Claves(Claves::default())).seed(2));
        let fresh = |sound| Renderer::new(44_100).unwrap().render(sound).unwrap();
        let mut renderer = Renderer::new(44_100).unwrap();
        for sound in [&long, &short, &chord, &hit, &plucked, &run, &long, &hit] {
            assert_eq!(renderer.render(sound).unwrap(), fresh(sound));
        }
        let mut out = vec![0.5];
        let appended = renderer.render_into(&chord, &mut out).unwrap();
        assert_eq!((out[0], appended), (0.5, out.len() - 1));
        assert_eq!(out[1..], fresh(&chord).samples);
        let unseeded = Sound::Note(Note::new(plain_tone(), 440.0, Micros(30_000)));
        assert_eq!(fresh(&short), fresh(&unseeded));
    }

    #[test]
    fn compares_and_shows_without_its_buffers() {
        let mut used = Renderer::new(44_100).unwrap().with_data(Data::default());
        used.render(&Sound::Note(Note::new(
            Instrument::PlainTone(PlainTone::default()),
            440.0,
            Micros(1000),
        )))
        .unwrap();
        assert_eq!(used, Renderer::new(44_100).unwrap());
        assert_ne!(used, Renderer::new(48_000).unwrap());
        assert_eq!(
            format!("{used:?}"),
            "Renderer { sample_rate: 44100, data: Data { organ: None }, .. }"
        );
    }

    /// Up to where it is let go a note is the same however long it is held,
    /// its level too; what follows is its release, which `cut` leaves out.
    /// A voice sizes its approach to the time held.
    #[test]
    fn lets_a_note_go_after_its_length() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for instrument in instruments() {
            let instrument = match instrument {
                Instrument::Voice(voice) => Instrument::Voice(voice.approach_for(Micros(300_000))),
                other => other,
            };
            let kind = instrument.kind();
            let note =
                |millis| Note::new(instrument.clone(), 220.0, Micros::from_millis(millis)).seed(2);
            let long = renderer.render(&Sound::Note(note(4000))).unwrap();
            for millis in [60, 200, 700, 1450, 2000] {
                let whole = renderer.render(&Sound::Note(note(millis))).unwrap();
                let held = 48 * millis as usize;
                assert_eq!(whole.held, held, "{kind:?}");
                let off = whole.samples[..held]
                    .iter()
                    .zip(&long.samples)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                assert!(off < 2e-3, "{kind:?} {millis}: {off}");
                let release = renderer.render(&Sound::Release(note(millis))).unwrap();
                assert_eq!(release.held, 0);
                assert!(
                    whole.samples[held..] == release.samples,
                    "{kind:?} {millis}"
                );
                let past = whole.samples.len() - held;
                assert!((1..=96_000).contains(&past), "{kind:?} {past}");
                let cut = whole.clone().cut();
                assert_eq!((cut.samples.len(), cut.held), (held, held));
                assert!(cut.samples[..held - 960] == whole.samples[..held - 960]);
                assert!(cut.samples[held - 1].abs() < 1e-3);
            }
        }
    }

    /// A chord is let go as a note is, a run where its last note ends, a
    /// rest after it or not.
    #[test]
    fn lets_chords_and_runs_go() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for instrument in instruments() {
            let kind = instrument.kind();
            if instrument.supports(Capability::Chord) {
                let chord = Chord::new(instrument.clone(), vec![220.0, 330.0], Micros(500_000));
                let chord = renderer.render(&Sound::Chord(chord)).unwrap();
                assert_eq!(chord.held, 24_000, "{kind:?}");
                assert!(chord.samples.len() >= 24_000 + 14_400, "{kind:?}");
            }
            if instrument.supports(Capability::Run) {
                let mut run = |rest: i64| {
                    let mut steps = vec![Step::note(220.0, Micros(500_000))];
                    steps.extend((rest > 0).then(|| Step::rest(Micros(rest))));
                    let run = Run::new(instrument.clone(), steps);
                    renderer.render(&Sound::Run(run)).unwrap()
                };
                let (plain, rested) = (run(0), run(300_000));
                assert_eq!((plain.held, rested.held), (24_000, 24_000), "{kind:?}");
                assert_eq!(rested.samples.len(), 48 * 800, "{kind:?}");
                assert!(rested.samples[..plain.samples.len()] == plain.samples);
                assert!(
                    rested.samples[plain.samples.len()..]
                        .iter()
                        .all(|&s| s == 0.0)
                );
            }
        }
    }

    /// Every instrument, the organ aside, whose stops are not here.
    fn instruments() -> Vec<Instrument> {
        vec![
            Instrument::PlainTone(PlainTone::default()),
            Instrument::Piano(Piano::default()),
            Instrument::Harp(Harp::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::Voice(Voice::new(Singer::female())),
        ]
    }

    #[test]
    fn checks_the_emphasis_of_a_note() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for instrument in instruments() {
            let note = Note::new(instrument.clone(), 440.0, Micros(100_000));
            let plain = renderer.render(&Sound::Note(note.clone())).unwrap();
            for zero in [0.0, -0.0] {
                let sound = Sound::Note(note.clone().emphasis(zero));
                assert_eq!(renderer.render(&sound).unwrap(), plain, "{instrument:?}");
            }
            for emphasis in [-1.01, 1.01, f64::NAN, f64::INFINITY] {
                assert_eq!(
                    renderer.render(&Sound::Note(note.clone().emphasis(emphasis))),
                    Err(Error::InvalidEmphasis { at: None }),
                    "{instrument:?} {emphasis}"
                );
            }
            for emphasis in [-1.0, 0.5, 1.0] {
                if instrument.supports(Capability::Emphasis) {
                    let sound = Sound::Note(note.clone().emphasis(emphasis));
                    assert_ne!(renderer.render(&sound).unwrap(), plain, "{instrument:?}");
                    continue;
                }
                assert_eq!(
                    renderer.render(&Sound::Note(note.clone().emphasis(emphasis))),
                    Err(unsupported(&instrument, Capability::Emphasis)),
                    "{instrument:?} {emphasis}"
                );
            }
        }
    }

    #[test]
    fn checks_the_emphasis_of_each_note_of_a_chord() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for instrument in instruments() {
            if !instrument.supports(Capability::Chord) {
                continue;
            }
            let mut render = |emphasis: &[f64]| {
                let hz = vec![220.0, 330.0, 440.0];
                let chord = Chord::new(instrument.clone(), hz, Micros(200_000));
                renderer.render(&Sound::Chord(chord.emphasis(emphasis.to_vec())))
            };
            let plain = render(&[]).unwrap();
            assert_eq!(render(&[0.0, -0.0, 0.0]).unwrap(), plain);
            for (emphasis, at) in [
                (&[0.0, 0.0][..], None),
                (&[0.5; 4], None),
                (&[0.5, 1.5, 2.0], Some(1)),
                (&[0.0, 0.0, f64::NAN], Some(2)),
            ] {
                assert_eq!(
                    render(emphasis),
                    Err(Error::InvalidEmphasis { at }),
                    "{instrument:?} {emphasis:?}"
                );
            }
            let one = render(&[0.0, 0.0, 0.5]);
            if instrument.supports(Capability::Emphasis) {
                assert_ne!(one.unwrap(), plain, "{instrument:?}");
            } else {
                assert_eq!(one, Err(unsupported(&instrument, Capability::Emphasis)));
            }
        }
    }
}
