//! A voice's runs: Tontreffer's `VoiceMelody` (`lib/tone/tone_layer.dart`
//! at 9c4d57a1d), a melody sung as legato lines split at rests and
//! repeated pitches, each line at note loudness, the sum held to a peak
//! of 0.89.

use super::blend::tail;
use super::model::{Line, sing};
use super::{Phone, Voice, Vowel};
use crate::instrument::Instrument;
use crate::renderer::Scratch;
use crate::sound::{Join, Onset, Run, Step};
use crate::synth::glide::PitchStep;
use crate::synth::run::hold_peak;
use crate::time::{Micros, samples_for};

/// How long a voice takes to glide to the next note of a line (81 ms
/// median in Annotated-VocalSet, 87 ms in vocadito), and how long after
/// the note's start it reaches it; a line's notes fade out over the first
/// at its end.
pub(crate) const GLIDE: Micros = Micros(80_000);
pub(crate) const GLIDE_REACHED: Micros = Micros(60_000);

/// How much earlier a note ends before a repeat of its pitch, so the
/// repeat starts anew: this, or a quarter of the note if it is at most
/// twice as long.
const REPEAT_GAP: Micros = Micros(50_000);

/// A note of a line.
struct LineNote {
    hz: f64,
    length: Micros,
    vowel: Option<Vowel>,
}

/// A legato line of a run: its notes from `start`, after a repeat of the
/// pitch before if `repeat`.
struct Stretch {
    start: Micros,
    notes: Vec<LineNote>,
    repeat: bool,
}

/// Appends the run of `steps`, already checked, sung by `voice`, to
/// `out` at `rate`, every line from `seed`; returns how many samples it
/// appended.
pub(crate) fn render_run(
    steps: &[Step],
    voice: &Voice,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let (stretches, length) = stretches_of(steps);
    let start = out.len();
    if stretches.is_empty() {
        let total = samples_for(length, rate) as usize;
        out.resize(start + total, 0.0);
        return total;
    }
    let total = samples_for(length, rate) as usize + tail(voice, rate);
    // parity: 106
    if let [only] = stretches.as_slice()
        && only.start.0 == 0
    {
        sing_stretch(only, voice, seed, rate, scratch, out);
        out.resize(start + total, 0.0);
        return total;
    }
    out.resize(start + total, 0.0);
    let mut sung = Vec::new();
    for stretch in &stretches {
        sung.clear();
        // parity: 105
        sing_stretch(stretch, voice, seed, rate, scratch, &mut sung);
        let from = samples_for(stretch.start, rate) as usize;
        let mix = &mut out[start + from..];
        for (sample, &line) in mix.iter_mut().zip(&sung) {
            // parity: 41
            *sample = (f64::from(*sample) + f64::from(line)) as f32;
        }
    }
    hold_peak(&mut out[start..]);
    total
}

/// A legato line of a melody, for the planner: the `notes` of it, from
/// `start`, as a run of its own that sounds as the line does in the run
/// of the whole.
pub(crate) struct SungLine {
    pub(crate) start: Micros,
    pub(crate) notes: usize,
    pub(crate) run: Run,
}

/// The legato lines of `steps` as `voice` sings them, each a run of its
/// own.
pub(crate) fn lines(voice: &Voice, steps: &[Step]) -> Vec<SungLine> {
    let (stretches, _) = stretches_of(steps);
    stretches
        .into_iter()
        .map(|stretch| {
            let voice = if stretch.repeat {
                voice.clone().approach_for(Micros(0))
            } else {
                voice.clone()
            };
            let steps: Vec<Step> = stretch
                .notes
                .iter()
                .map(|note| match note.vowel {
                    Some(vowel) => Step::sung(note.hz, note.length, Join::Auto, vowel),
                    None => Step::note(note.hz, note.length),
                })
                .collect();
            SungLine {
                start: stretch.start,
                notes: steps.len(),
                run: Run::new(Instrument::Voice(voice), steps),
            }
        })
        .collect()
}

/// The legato lines of `steps` and the run's length: a line ends at a
/// rest; a new one starts after it, and on a note started anew, its pitch
/// approached, and on a repeat of the pitch before, not approached, the
/// note before ending [`REPEAT_GAP`] early.
fn stretches_of(steps: &[Step]) -> (Vec<Stretch>, Micros) {
    let mut stretches = Vec::new();
    let mut current: Option<Stretch> = None;
    let mut at = Micros(0);
    for step in steps {
        match step {
            Step::Rest(length) => {
                stretches.extend(current.take());
                at = Micros(at.0.saturating_add(length.0));
            }
            Step::Note(note) => {
                let new = LineNote {
                    hz: note.hz,
                    length: note.length,
                    vowel: match note.phone {
                        Some(Phone::Vowel(vowel)) => Some(vowel),
                        _ => None,
                    },
                };
                let anew = matches!(note.join, Join::Onset(Onset::Natural));
                match current.as_mut() {
                    Some(stretch)
                        if stretch.notes.last().is_some_and(|last| last.hz == note.hz) =>
                    {
                        let before = stretch.notes.last_mut().expect("a note");
                        let gap = if before.length.0 > REPEAT_GAP.0 * 2 {
                            REPEAT_GAP
                        } else {
                            Micros(before.length.0 / 4)
                        };
                        before.length = Micros(before.length.0 - gap.0);
                        stretches.extend(current.replace(Stretch {
                            start: at,
                            notes: vec![new],
                            repeat: true,
                        }));
                    }
                    Some(stretch) if !anew => stretch.notes.push(new),
                    _ => {
                        stretches.extend(current.replace(Stretch {
                            start: at,
                            notes: vec![new],
                            repeat: false,
                        }));
                    }
                }
                at = Micros(at.0.saturating_add(note.length.0));
            }
        }
    }
    stretches.extend(current);
    (stretches, at)
}

/// Appends `stretch` sung by `voice` with `seed` to `out` at `rate`, at
/// note loudness: one tone gliding from note to note, each reached
/// [`GLIDE_REACHED`] after its start, its approach sized for its first
/// note (or as the voice asks) and none on a repeat.
fn sing_stretch(
    stretch: &Stretch,
    voice: &Voice,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) {
    let mut steps = Vec::with_capacity(stretch.notes.len());
    let mut offset = Micros(0);
    for (i, note) in stretch.notes.iter().enumerate() {
        let first = i == 0;
        steps.push(PitchStep {
            frequency: note.hz,
            end: if first {
                Micros(0)
            } else {
                Micros(offset.0 + GLIDE_REACHED.0)
            },
            glide: if first { Micros(0) } else { GLIDE },
        });
        offset = Micros(offset.0 + note.length.0);
    }
    let vowels: Option<Vec<Vowel>> = match voice.phone {
        Phone::Vowel(own) if stretch.notes.iter().any(|note| note.vowel.is_some()) => Some(
            stretch
                .notes
                .iter()
                .map(|note| note.vowel.unwrap_or(own))
                .collect(),
        ),
        _ => None,
    };
    let first = &stretch.notes[0];
    let line = Line {
        steps: &steps,
        vowels: vowels.as_deref(),
        release: GLIDE,
        first_note: voice.approach_for.unwrap_or(first.length),
        slide: if stretch.repeat { 0.0 } else { 1.0 },
    };
    sing(first.hz, offset, voice, &line, seed, rate, scratch, out);
}
