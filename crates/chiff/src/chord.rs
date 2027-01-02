//! Chords on the keyboards (piano, harpsichord, organ): each key's note as
//! it sounds alone, mixed, and the chord set to note loudness as one sound.

use crate::error::Error;
use crate::instrument::cello::pizzicato;
use crate::instrument::{Instrument, Organ, guitar, harp, harpsichord, organ, piano};
use crate::math;
use crate::plan::{MIN_CLIP, held_samples, shortest_of};
use crate::renderer::{MAX_RENDER, Renderer};
use crate::signal::{from_db, peak_of};
use crate::sound::{Chord, Note, Sound, pitch_order};
use crate::synth::fade_out;
use crate::synth::let_go::Level;
use crate::synth::loudness::{LEVEL_REFERENCE, MAX_PEAK, note_loudness_gain_of};
use crate::time::{Micros, samples_for};

/// How long a note rendered longer than it is held fades out, as the
/// piano's and the harpsichord's own do.
const FADE: Micros = Micros(80_000);

impl Renderer {
    /// Appends `chord`, checked, each note from its place in `starts` to
    /// the chord's end, to `out`; returns how many samples it appended.
    pub(crate) fn render_keys(
        &mut self,
        chord: &Chord,
        starts: &[Micros],
        out: &mut Vec<f32>,
    ) -> Result<usize, Error> {
        if let Instrument::Organ(organ) = chord.instrument {
            return self.render_pipes(organ, chord, starts, out);
        }
        let sum = self.keys_together(chord, starts)?;
        let gain = self.gain_of(&sum);
        self.scratch().level = Some(Level {
            to_peak: 1.0,
            to_loudness: gain,
            start: None,
        });
        out.extend(sum.iter().map(|&s| (f64::from(s) * gain) as f32));
        Ok(sum.len())
    }

    /// As [`Renderer::render_keys`], on the organ, which goes on as it
    /// starts: at the level of the chord held for [`LEVEL_REFERENCE`], so
    /// that a longer chord begins as a shorter one does. The swell box takes its
    /// share after that, or the level would give it back.
    fn render_pipes(
        &mut self,
        organ: Organ,
        chord: &Chord,
        starts: &[Micros],
        out: &mut Vec<f32>,
    ) -> Result<usize, Error> {
        let rate = self.sample_rate();
        let stops = self.organ_stops(organ)?;
        let count = samples_for(chord.length, rate) as usize;
        let mut held = chord.clone();
        held.length = chord.length.max(Micros(LEVEL_REFERENCE.0 + FADE.0));
        let mut sum = self.keys_together(&held, starts)?;
        let measured = samples_for(LEVEL_REFERENCE, rate) as usize;
        let gain = self.gain_of(&sum[..measured]);
        if count < sum.len() {
            sum.truncate(count);
            fade_out(&mut sum, samples_for(FADE, rate) as usize);
        }
        let peak = peak_of(&sum);
        let gain = if peak > 0.0 {
            math::min(gain, MAX_PEAK / peak)
        } else {
            gain
        };
        let start = out.len();
        out.extend(sum.iter().map(|&s| (f64::from(s) * gain) as f32));
        let values = &mut self.scratch().values;
        organ::swell::through(stops, chord.swell, rate, values, &mut out[start..]);
        Ok(count)
    }

    /// What sounds of `chord` from sample `held` on, all its keys let go
    /// there (piano, harpsichord, guitar, harp, plucked cello): the releases of its notes at the level
    /// the chord has rendered for its length.
    pub(crate) fn render_keys_let_go(
        &mut self,
        chord: &Chord,
        held: usize,
    ) -> Result<Vec<f32>, Error> {
        let starts = self.check_chord(chord, MAX_RENDER)?;
        let sound = Sound::Chord(chord.clone());
        if let Instrument::Guitar(played) = &chord.instrument {
            let mut out = Vec::new();
            let rate = self.sample_rate();
            self.levelled(&sound, |renderer| {
                let scratch = renderer.scratch();
                guitar::let_go_chord(played, chord, &starts, held, rate, scratch, &mut out)
            });
            return Ok(out);
        }
        if let Instrument::Harp(played) = &chord.instrument {
            let mut out = Vec::new();
            let rate = self.sample_rate();
            self.levelled(&sound, |renderer| {
                let scratch = renderer.scratch();
                harp::let_go_chord(played, chord, &starts, held, rate, scratch, &mut out)
            });
            return Ok(out);
        }
        if let Instrument::Cello(played) = &chord.instrument {
            let mut out = Vec::new();
            let rate = self.sample_rate();
            self.levelled(&sound, |renderer| {
                let scratch = renderer.scratch();
                pizzicato::let_go_chord(played, chord, &starts, held, rate, scratch, &mut out)
            });
            return Ok(out);
        }
        let gain = self.levelled(&sound, |renderer| {
            let to_loudness = match renderer.scratch().level {
                Some(level) => level.to_loudness,
                None => {
                    let sum = renderer.keys_together(chord, &starts)?;
                    renderer.gain_of(&sum)
                }
            };
            renderer.scratch().level = Some(Level {
                to_peak: 1.0,
                to_loudness,
                start: None,
            });
            Ok(to_loudness)
        })?;
        let rate = self.sample_rate();
        let mut out = vec![0.0f32; let_go_samples(chord, rate)];
        for i in pitch_order(&chord.hz) {
            let from = samples_for(starts[i], rate) as usize;
            let Some(length) = held
                .checked_sub(from)
                .filter(|&held| held > 0)
                .and_then(|held| shortest_of(held, rate))
            else {
                continue;
            };
            let mut release = Vec::new();
            self.render_clip_into(&Sound::Release(key(chord, i, length)), &mut release)?;
            add(&mut out, &release, share(chord, i));
        }
        for s in &mut out {
            *s = (f64::from(*s) * gain) as f32;
        }
        Ok(out)
    }

    /// Those `strings` of `chord`, a guitar's strum, a bit each, as they sound in
    /// it: held for its length, or from sample `held` on, let go there. The parts
    /// of a strum add up to it.
    pub(crate) fn render_strings(
        &mut self,
        chord: &Chord,
        strings: u8,
        held: Option<usize>,
    ) -> Result<Vec<f32>, Error> {
        let starts = self.check_chord(chord, MAX_RENDER)?;
        let Instrument::Guitar(guitar) = &chord.instrument else {
            unreachable!("only a guitar's strums are parted by their strings");
        };
        // One level for all parts, however long each is.
        let last = starts.iter().max().map_or(0, |start| start.0 + 1);
        let shortest = Sound::Chord(Chord {
            length: MIN_CLIP.max(Micros(last)),
            ..chord.clone()
        });
        let rate = self.sample_rate();
        let mut out = Vec::new();
        self.levelled(&shortest, |renderer| {
            let scratch = renderer.scratch();
            guitar::render_strings(
                guitar, chord, &starts, strings, held, rate, scratch, &mut out,
            )
        });
        Ok(out)
    }

    /// The notes of `chord` mixed, from the lowest up, each rounded at its
    /// gain as Tontreffer's layers are, before the chord is levelled.
    pub(crate) fn keys_together(
        &mut self,
        chord: &Chord,
        starts: &[Micros],
    ) -> Result<Vec<f32>, Error> {
        let rate = self.sample_rate();
        let length = held_samples(chord.instrument.kind(), chord.length, rate);
        let mut sum = vec![0.0f32; length];
        for i in pitch_order(&chord.hz) {
            let from = (samples_for(starts[i], rate) as usize).min(length);
            let held = Micros(chord.length.0 - starts[i].0);
            let short = starts[i].0 > 0 && held < MIN_CLIP;
            let mut played = Vec::new();
            if short {
                // A late note as loud as the others: a short render's level
                // is its own.
                self.render_clip_into(&Sound::Note(key(chord, i, MIN_CLIP)), &mut played)?;
                played.truncate(length - from);
                fade_out(&mut played, samples_for(FADE, rate) as usize);
            } else {
                self.render_clip_into(&Sound::Note(key(chord, i, held)), &mut played)?;
            }
            add(&mut sum[from..], &played, share(chord, i));
        }
        Ok(sum)
    }

    fn gain_of(&mut self, samples: &[f32]) -> f64 {
        let rate = self.sample_rate();
        note_loudness_gain_of(samples, rate, self.weighted())
    }
}

/// How many samples the release of `chord` has: its longest note's.
pub(crate) fn let_go_samples(chord: &Chord, rate: u32) -> usize {
    let length = |hz| match chord.instrument {
        Instrument::Guitar(_) => guitar::RELEASE,
        Instrument::Harp(_) => harp::RELEASE,
        Instrument::Cello(_) => pizzicato::RELEASE,
        Instrument::Piano(_) => piano::release_length(hz, chord.pedal),
        _ => harpsichord::release::length(hz),
    };
    let longest = chord.hz.iter().map(|&hz| length(hz)).max();
    samples_for(longest.unwrap_or(Micros(0)), rate).max(0) as usize
}

/// Note `i` of `chord`, `length` long, in an open swell box.
fn key(chord: &Chord, i: usize, length: Micros) -> Note {
    Note {
        key: chord.keys.get(i).copied(),
        ..Note::new(chord.instrument.clone(), chord.hz[i], length)
            .seed(chord.seed)
            .emphasis(chord.emphasis.get(i).copied().unwrap_or(0.0))
            .pedal(chord.pedal)
    }
}

/// The gain of note `i` of `chord` by its accent.
fn share(chord: &Chord, i: usize) -> f64 {
    match &chord.accent {
        Some(accent) if chord.hz[i] == chord.hz[accent.index] => from_db(accent.boost_db),
        _ => 1.0,
    }
}

fn add(sum: &mut [f32], samples: &[f32], gain: f64) {
    for (to, &s) in sum.iter_mut().zip(samples) {
        *to += (f64::from(s) * gain) as f32;
    }
}

#[cfg(test)]
mod tests;
