//! A sound handed to its instrument's model, and let go after its length.

use super::check::{check_harpsichord, check_vibrato, unsupported};
use super::{MAX_RENDER, Renderer, Samples};
use crate::error::Error;
use crate::instrument::{
    Capability, Closing, Guitar, Instrument, OrganTouch, Piano, cello, clarinet, claves, flute,
    guitar, harp, harpsichord, metronome, organ, piano, plain_tone, voice,
};
use crate::plan::{MIN_CLIP, coda};
use crate::sound::{Chord, Note, Onset, Sound, Step, Strength};
use crate::synth::fade_out;
use crate::time::{Micros, samples_for};

impl Renderer {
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
                check_vibrato(flute.vibrato)?;
                flute::render_note(
                    note.hz,
                    note.length,
                    flute,
                    note.emphasis,
                    share,
                    true,
                    note.seed as i64,
                    self.sample_rate,
                    &mut self.scratch,
                    &mut samples,
                );
            }
            Instrument::Cello(ref cello) => {
                check_vibrato(cello.vibrato)?;
                cello::render_note(
                    cello,
                    note.hz,
                    note.length,
                    share,
                    true,
                    note.seed as i64,
                    self.sample_rate,
                    &mut samples,
                );
            }
            Instrument::Clarinet(ref clarinet) => {
                clarinet::render_note(
                    note.hz,
                    note.length,
                    clarinet.sound,
                    note.emphasis,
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
            lead_in: 0,
            samples,
        })
    }

    /// Appends the sound to `out`; returns the sample of it where it is let
    /// go. On error, `out` is as before.
    pub(super) fn append(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error> {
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
                        self.scratch.lead_in = voice::render_run(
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
                Ok((self.scratch.lead_in + held).min(out.len() - start))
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
    /// ([`crate::plan::Clip`]): the mixing of a plan lets them go.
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
                        note,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                Instrument::Flute(_) | Instrument::Clarinet(_) | Instrument::Cello(_) => {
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
                        organ,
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
            Sound::Run(run) => {
                let start = out.len();
                let lead_in = match run.instrument {
                    Instrument::Organ(organ) => {
                        let stops = self.organ_stops(organ)?;
                        if organ.touch == OrganTouch::Articulated {
                            return Err(unsupported(&run.instrument, Capability::Run));
                        }
                        self.check_run(run)?;
                        organ::run::render(
                            stops,
                            organ,
                            &run.steps,
                            run.seed as i64,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        )
                    }
                    Instrument::Guitar(ref guitar) if !run.emphases.is_empty() => {
                        // Checked note by note by the planner.
                        guitar::render_slurred(
                            guitar,
                            &run.steps,
                            &run.emphases,
                            run.palm_mute,
                            run.seed,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        );
                        0
                    }
                    Instrument::Guitar(ref guitar) => {
                        self.check_run(run)?;
                        guitar::render_run(
                            guitar,
                            &run.steps,
                            run.seed,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        )
                    }
                    Instrument::Flute(ref flute) => {
                        check_vibrato(flute.vibrato)?;
                        self.check_run(run)?;
                        flute::run::render(
                            &run.steps,
                            flute,
                            run.seed as i64,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        )
                    }
                    Instrument::Voice(ref sung) => {
                        self.check_sung(sung, run)?;
                        voice::render_run(
                            &run.steps,
                            sung,
                            false,
                            run.seed as i64,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        )
                    }
                    Instrument::Cello(ref cello) => {
                        check_vibrato(cello.vibrato)?;
                        let rate = self.sample_rate;
                        if let Some(passage) = &run.passage {
                            // Checked note by note by the planner.
                            cello::passage::render(cello, run, passage, rate, out);
                            0
                        } else {
                            self.check_run(run)?;
                            cello::render_run(cello, &run.steps, run.seed as i64, rate, out)
                        }
                    }
                    Instrument::Clarinet(ref clarinet) => {
                        self.check_run(run)?;
                        clarinet::run::render(
                            &run.steps,
                            clarinet.sound,
                            run.seed as i64,
                            self.sample_rate,
                            &mut self.scratch,
                            out,
                        )
                    }
                    _ => return Err(unsupported(&run.instrument, Capability::Run)),
                };
                self.scratch.lead_in = lead_in;
                Ok(out.len() - start)
            }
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
                        note,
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

    /// Appends the flute's or the clarinet's `note`, with `start_only` as
    /// the start of a longer note, cut at its length with no release or
    /// tail; other instruments are `Unsupported` as tongued.
    pub(super) fn render_wind_note(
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
                check_vibrato(flute.vibrato)?;
                self.check_note(note, MAX_RENDER)?;
                Ok(flute::render_note(
                    note.hz,
                    note.length,
                    flute,
                    note.emphasis,
                    share,
                    start_only,
                    note.seed as i64,
                    self.sample_rate,
                    &mut self.scratch,
                    out,
                ))
            }
            Instrument::Cello(ref cello) => {
                check_vibrato(cello.vibrato)?;
                self.check_note(note, MAX_RENDER)?;
                Ok(cello::render_note(
                    cello,
                    note.hz,
                    note.length,
                    share,
                    start_only,
                    note.seed as i64,
                    self.sample_rate,
                    out,
                ))
            }
            Instrument::Clarinet(ref clarinet) => {
                self.check_note(note, MAX_RENDER)?;
                Ok(clarinet::render_note(
                    note.hz,
                    note.length,
                    clarinet.sound,
                    note.emphasis,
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
}

fn guitar_note<'a>(guitar: &'a Guitar, note: &Note) -> guitar::Alone<'a> {
    guitar::Alone {
        guitar,
        hz: note.hz,
        emphasis: note.emphasis,
        palm: note.palm_mute,
        seed: note.seed,
    }
}

pub(super) fn piano_key<'a>(piano: &'a Piano, note: &Note) -> piano::Key<'a> {
    piano::Key {
        piano,
        hz: note.hz,
        emphasis: note.emphasis,
        seed: note.seed,
    }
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
