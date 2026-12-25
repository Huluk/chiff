//! Chords on the keyboards (piano, harpsichord, organ): each key's note as
//! it sounds alone, mixed, and the chord set to note loudness as one sound.

use crate::error::Error;
use crate::instrument::{Instrument, guitar, harp, harpsichord, piano};
use crate::plan::{MIN_CLIP, held_samples, shortest_of};
use crate::renderer::Renderer;
use crate::signal::from_db;
use crate::sound::{Chord, Note, Sound, pitch_order};
use crate::synth::let_go::Level;
use crate::synth::loudness::note_loudness_gain_of;
use crate::synth::rise;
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

    /// What sounds of `chord` from sample `held` on, all its keys let go
    /// there (piano, harpsichord, guitar, harp): the releases of its notes at the level
    /// the chord has rendered for its length.
    pub(crate) fn render_keys_let_go(
        &mut self,
        chord: &Chord,
        held: usize,
    ) -> Result<Vec<f32>, Error> {
        let starts = self.check_chord(chord)?;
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
            let release = self.render(&Sound::Release(key(chord, i, length)))?;
            add(&mut out, &release.samples, share(chord, i));
        }
        for s in &mut out {
            *s = (f64::from(*s) * gain) as f32;
        }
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
            let played = if short && !matches!(chord.instrument, Instrument::Organ(_)) {
                // A late note as loud as the others: a short render's level
                // is its own.
                let mut played = self.render(&Sound::Note(key(chord, i, MIN_CLIP)))?.samples;
                played.truncate(length - from);
                fade_out(&mut played, samples_for(FADE, rate) as usize);
                played
            } else {
                self.render(&Sound::Note(key(chord, i, held)))?.samples
            };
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
    let length = match chord.instrument {
        Instrument::Guitar(_) => |_| guitar::RELEASE,
        Instrument::Harp(_) => |_| harp::RELEASE,
        Instrument::Piano(_) => piano::release_length,
        _ => harpsichord::release::length,
    };
    let longest = chord.hz.iter().map(|&hz| length(hz)).max();
    samples_for(longest.unwrap_or(Micros(0)), rate).max(0) as usize
}

/// Note `i` of `chord`, `length` long.
fn key(chord: &Chord, i: usize, length: Micros) -> Note {
    Note {
        key: chord.keys.get(i).copied(),
        ..Note::new(chord.instrument.clone(), chord.hz[i], length)
            .seed(chord.seed)
            .emphasis(chord.emphasis.get(i).copied().unwrap_or(0.0))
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

/// `samples` faded out over their last `over`, at most half of them, by a
/// raised cosine.
fn fade_out(samples: &mut [f32], over: usize) {
    let over = over.min(samples.len() / 2);
    for (left, s) in samples.iter_mut().rev().take(over).enumerate() {
        *s = (f64::from(*s) * rise(left as f64 / over as f64)) as f32;
    }
}

#[cfg(test)]
mod tests;
