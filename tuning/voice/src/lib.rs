//! The voice's recipe: held notes of sung recordings measured as
//! Tontreffer's second voice fit measured them (`tool/voice_fit/`), and
//! chiff's two voices fitted to the men and the women of VocalSet.

pub mod endings;
pub mod first;
pub mod fit;
pub mod labels;
pub mod octaves;
pub mod score;
pub mod voices;

use chiff::InstrumentKind;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::notes::{self, Note, RATE};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use labels::Labels;
use octaves::Octave;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// VocalSet's techniques measured, as in the second fit: arpeggios, scales
/// and long tones, straight, with vibrato and loud and slow.
pub const VOCALSET_TAKES: [&str; 6] = [
    "arpeggios/slow_forte",
    "arpeggios/straight",
    "arpeggios/vibrato",
    "long_tones/straight",
    "scales/straight",
    "scales/vibrato",
];

/// Takes of a test singer that the second fit did not have either.
const NOT_FITTED: &str = "female2/arpeggios/vibrato/";

/// The voice's recipe.
pub struct VoiceRecipe;

/// One file's held notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Take {
    /// What its name tells.
    pub labels: Labels,
    /// Its notes, octave errors corrected.
    pub notes: Vec<Sung>,
    /// Notes left out, their pitch matching no octave of the reference.
    pub dropped: usize,
}

/// A held note, measured again where it was read an octave off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sung {
    /// The note, at its corrected pitch.
    pub note: Note,
    /// Semitones its pitch was moved by: 0, 12 or -12.
    pub octave: i32,
}

/// The constants of the men's and the women's voice.
pub struct Tuned {
    pub constants: Vec<(String, f64)>,
    /// What the recordings gave where the inputs changed it.
    pub instead_of: BTreeMap<String, f64>,
}

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.constants.clone()
    }
}

impl Recipe for VoiceRecipe {
    const NAME: &'static str = "voice";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Voice);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/voice/fitted.tsv";
    type Measured = Take;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["vocalset", "csd", "cantoria"]
    }

    fn needs(&self, corpus: &str, row: &Row) -> bool {
        let taken = |take: &str| row.path.contains(&format!("/{take}/"));
        corpus != "vocalset"
            || VOCALSET_TAKES.iter().any(|take| taken(take)) && !row.path.starts_with(NOT_FITTED)
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Take>> {
        let name = corpus.manifest.corpus.as_str();
        let Some(labels) = labels::of(name, row)? else {
            return Ok(None);
        };
        let audio = Audio::read_wav(file)?.halved_to(RATE);
        let found = notes::notes(&audio.samples, audio.rate);
        let decide: Box<dyn Fn(&Note) -> Octave> = match name {
            "csd" => {
                let score = score_of(corpus, row, &labels)?;
                Box::new(move |n| octaves::by_score(&score, n))
            }
            "cantoria" => {
                let path = row
                    .path
                    .replace("Audio/", "F0_pyin/")
                    .replace(".wav", ".csv");
                let text = std::fs::read_to_string(corpus.file(&path)?)?;
                let track =
                    octaves::read_track(&text).map_err(|e| Error::new(format!("{path}: {e}")))?;
                Box::new(move |n| octaves::by_track(&track, n))
            }
            _ => Box::new(|_| Octave::Shift(0)),
        };
        let mut take = Take {
            labels,
            notes: Vec::new(),
            dropped: 0,
        };
        for note in found {
            match decide(&note) {
                Octave::Drop => take.dropped += 1,
                Octave::Shift(0) => take.notes.push(Sung { note, octave: 0 }),
                Octave::Shift(octave) => {
                    let f0 = note.f0 * 2f64.powf(f64::from(octave) / 12.0);
                    let note = notes::at_pitch(&audio.samples, audio.rate, &note, f0);
                    take.notes.push(Sung { note, octave });
                }
            }
        }
        Ok(Some(take))
    }

    fn columns(&self) -> Vec<String> {
        [
            "part",
            "vowel",
            "take",
            "start_s",
            "length_s",
            "f0_hz",
            "octave",
            "noise_db",
            "vibrato_hz",
            "vibrato_cents",
            "attack_ms",
            "phrase_start",
            "attack_slope_ms",
            "vibrato_delay_ms",
            "harmonics_db",
        ]
        .map(String::from)
        .to_vec()
    }

    fn summary(&self, takes: &[&Take]) -> String {
        let dropped: usize = takes.iter().map(|t| t.dropped).sum();
        format!("{dropped} notes dropped")
    }

    fn lines(&self, take: &Take, _: &Row) -> Vec<Vec<String>> {
        let label = |c: Option<char>| c.map_or("-".to_string(), String::from);
        take.notes
            .iter()
            .map(|Sung { note: n, octave }| {
                let harmonics: Vec<String> = n.harmonics.iter().map(|&h| number(h)).collect();
                vec![
                    label(take.labels.part),
                    label(take.labels.vowel),
                    take.labels.take.clone(),
                    number(Some(n.start)),
                    number(Some(n.length)),
                    number(Some(n.f0)),
                    octave.to_string(),
                    number(Some(n.noise_db)),
                    number(n.vibrato_rate),
                    number(n.vibrato_cents),
                    number(n.attack_ms),
                    u8::from(n.phrase_start).to_string(),
                    number(n.attack_slope_ms),
                    number(n.vibrato_delay_ms),
                    harmonics.join(","),
                ]
            })
            .collect()
    }

    fn fit(&self, data: &Selection<'_, Take>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        voices::fitted(data, cx)
    }

    fn shipped(&self) -> Tuned {
        Tuned {
            constants: voices::constants(),
            instead_of: BTreeMap::new(),
        }
    }

    /// The constants as the recordings have them and as they are after the
    /// inputs' choices, in chiff's `voice/kind.rs`.
    fn emit(&self, tuned: &Tuned) -> String {
        let mut table = "field\trecordings\tafter inputs.toml\n".to_string();
        for (field, value) in &tuned.constants {
            table += &match tuned.instead_of.get(field) {
                Some(found) => format!("{field}\t{found}\t{value}\n"),
                None => format!("{field}\t{value}\t\n"),
            };
        }
        table
    }

    fn report(&self, fit: &Fitted<Tuned>, validation: &Selection<'_, Take>) -> Result<String> {
        let errors = voices::errors(fit.value(), validation);
        Ok(format!(
            "# The voices\n\nError in dB by harmonic on singers held back:\n\n{errors}"
        ))
    }
}

/// A number as the Dart's table wrote it: one decimal from 100 on, else
/// two; empty for none.
fn number(x: Option<f64>) -> String {
    match x {
        None => String::new(),
        Some(x) if x.abs() >= 100.0 => format!("{x:.1}"),
        Some(x) => format!("{x:.2}"),
    }
}

/// The note-ons of the score of `row`'s piece and part: the corpus's MIDI
/// file whose name starts with the piece and names the part.
fn score_of(corpus: &Corpus<'_>, row: &Row, labels: &Labels) -> Result<Vec<(f64, u8)>> {
    let part = match labels.part {
        Some('S') => "soprano",
        Some('A') => "alto",
        Some('T') => "tenor",
        _ => "bajo",
    };
    let named = |path: &str| {
        let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
        let piece = name.split(|c: char| !c.is_ascii_lowercase()).next();
        name.ends_with(".mid") && piece == Some(labels.take.as_str()) && name.contains(part)
    };
    let scores: Vec<&Row> = corpus
        .manifest
        .rows
        .iter()
        .filter(|r| named(&r.path))
        .collect();
    let [score] = scores[..] else {
        return Err(Error::new(format!(
            "{}: {} scores of {} {part}, not one",
            row.path,
            scores.len(),
            labels.take
        )));
    };
    let data = std::fs::read(corpus.file(&score.path)?)?;
    score::note_ons(&data).map_err(|e| Error::new(format!("{}: {e}", score.path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_the_dart_wrote_them() {
        assert_eq!(number(Some(254.66)), "254.7");
        assert_eq!(number(Some(-6.866)), "-6.87");
        assert_eq!(number(Some(-100.04)), "-100.0");
        assert_eq!(number(None), "");
    }
}
