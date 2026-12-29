//! A voice's runs: Tontreffer's `VoiceMelody` (`lib/tone/tone_layer.dart`
//! at 9c4d57a1d), a melody sung as legato lines split at rests and
//! repeated pitches, each line at note loudness, the sum held to a peak
//! of 0.89.

use super::blend::tail;
use super::model::{Line, attack_point, late, sing};
use super::{Phone, Voice, Vowel};
use crate::instrument::Instrument;
use crate::renderer::Scratch;
use crate::sound::{Join, Onset, Run, Step};
use crate::synth::glide::PitchStep;
use crate::synth::run::hold_peak;
use crate::time::{Micros, sample_from, samples_for};

/// How long a voice takes to glide to the next note of a line (81 ms
/// median in Annotated-VocalSet, 87 ms in vocadito), halfway there at that
/// note's start; a line's notes fade out over as long at its end.
pub(crate) const GLIDE: Micros = Micros(80_000);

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

/// A legato line of a run, after a repeat of the pitch before if `repeat`: it
/// begins at `start`, `ahead` of its first note, so that this is heard on time.
struct Stretch {
    start: Micros,
    ahead: Micros,
    notes: Vec<LineNote>,
    repeat: bool,
    /// How long its first note is held.
    first: Micros,
}

impl Stretch {
    /// How long it sounds without its release.
    fn sounds(&self) -> Micros {
        let notes: i64 = self.notes.iter().map(|note| note.length.0).sum();
        Micros(self.ahead.0.saturating_add(notes))
    }

    fn end(&self) -> Micros {
        Micros(self.start.0.saturating_add(self.sounds().0))
    }
}

/// Appends the run of `steps`, already checked, sung by `voice`, to
/// `out` at `rate`, every line from `seed`; with `closes`, a line sounds on
/// past its end over its release, else it ends there. Returns how many
/// samples before its 0 it starts, for its notes to be heard on time.
pub(crate) fn render_run(
    steps: &[Step],
    voice: &Voice,
    closes: bool,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let sets_in = attack_point(voice, seed);
    let (stretches, length) = stretches_of(steps, closes, |_| sets_in);
    let start = out.len();
    if stretches.is_empty() {
        out.resize(start + samples_for(length, rate) as usize, 0.0);
        return 0;
    }
    let lead_in = (-sample_from(stretches[0].start, rate)).max(0);
    let total = (samples_for(length, rate) + lead_in) as usize + tail(voice, rate);
    if let [only] = stretches.as_slice()
        && sample_from(only.start, rate) + lead_in == 0
    {
        sing_stretch(only, voice, seed, rate, scratch, out);
        out.resize(start + total, 0.0);
        return lead_in as usize;
    }
    out.resize(start + total, 0.0);
    let mut sung = Vec::new();
    for stretch in &stretches {
        sung.clear();
        sing_stretch(stretch, voice, seed, rate, scratch, &mut sung);
        let from = (sample_from(stretch.start, rate) + lead_in) as usize;
        let mix = &mut out[start + from..];
        for (sample, &line) in mix.iter_mut().zip(&sung) {
            *sample = (f64::from(*sample) + f64::from(line)) as f32;
        }
    }
    hold_peak(&mut out[start..]);
    lead_in as usize
}

/// A legato line of a melody, for the planner: the `notes` of it, as a run of
/// its own that sounds as the line does in the run of the whole, from `start`,
/// `ahead` of its first note.
pub(crate) struct SungLine {
    pub(crate) start: Micros,
    pub(crate) ahead: Micros,
    pub(crate) notes: usize,
    pub(crate) run: Run,
}

/// The legato lines of `steps` as `voice` sings them, each a run of its
/// own, the one that starts with note k from `seed(k)`; with `closes`, longer
/// by its release.
pub(crate) fn lines(
    voice: &Voice,
    steps: &[Step],
    closes: bool,
    seed: impl Fn(usize) -> i64,
) -> Vec<SungLine> {
    let sets_in = |note| attack_point(voice, seed(note));
    let (stretches, _) = stretches_of(steps, closes, sets_in);
    stretches
        .into_iter()
        .map(|stretch| {
            let mut voice = voice.clone();
            if stretch.repeat {
                voice = voice.approach_for(Micros(0));
            } else if stretch.first != stretch.notes[0].length {
                voice.approach_for.get_or_insert(stretch.first);
            }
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
                ahead: stretch.ahead,
                notes: steps.len(),
                run: Run::new(Instrument::Voice(voice), steps),
            }
        })
        .collect()
}

/// The legato lines of `steps` and the run's length: a line ends at a
/// rest; a new one starts after it, and on a note started anew, its pitch
/// approached, and on a repeat of the pitch before, not approached, the
/// note before ending [`REPEAT_GAP`] early. With `closes`, the last note of
/// a line with a rest after it, or nothing, is longer by the time the line
/// fades out over, at most up to the next, and so may the run be. A line that
/// starts with note k sets in `sets_in(k)` after it begins, and begins that much
/// sooner.
fn stretches_of(
    steps: &[Step],
    closes: bool,
    sets_in: impl Fn(usize) -> Micros,
) -> (Vec<Stretch>, Micros) {
    let mut stretches: Vec<Stretch> = Vec::new();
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
                            ahead: Micros(0),
                            first: new.length,
                            notes: vec![new],
                            repeat: true,
                        }));
                    }
                    Some(stretch) if !anew => stretch.notes.push(new),
                    _ => {
                        stretches.extend(current.replace(Stretch {
                            start: at,
                            ahead: Micros(0),
                            first: new.length,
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
    begin_sooner(&mut stretches, sets_in);
    if closes {
        let mut next: Option<(Micros, bool)> = None;
        for stretch in stretches.iter_mut().rev() {
            // Before a repeat it has ended early for it to start anew.
            let ends = stretch.end().0;
            let after = match next {
                Some((_, true)) => Micros(0),
                Some((next, false)) => GLIDE.min(Micros((next.0 - ends).max(0))),
                None => GLIDE,
            };
            let last = stretch.notes.last_mut().expect("a note");
            last.length = Micros(last.length.0 + after.0);
            at = at.max(Micros(ends.saturating_add(after.0)));
            next = Some((stretch.start, stretch.repeat));
        }
    }
    (stretches, at)
}

/// Begins each of `stretches` sooner by how long its voice takes to set in: the
/// one before stops for it, but keeps half its last note. What that leaves too
/// little time for sets in late, its first note as much shorter, by up to half.
fn begin_sooner(stretches: &mut [Stretch], sets_in: impl Fn(usize) -> Micros) {
    let mut first = 0;
    for k in 0..stretches.len() {
        let ahead = sets_in(first).0;
        let (before, from) = stretches.split_at_mut(k);
        let stretch = &mut from[0];
        first += stretch.notes.len();
        let mut late = 0;
        if let Some(before) = before.last_mut() {
            // Before a repeat it has stopped already, for the voice to start anew.
            let rest = if stretch.repeat {
                0
            } else {
                stretch.start.0 - before.end().0
            };
            let last = before.notes.last_mut().expect("a note");
            let sooner = (ahead - rest).max(0).min(last.length.0 / 2);
            last.length.0 -= sooner;
            late = (ahead - rest - sooner).max(0);
        }
        let note = &mut stretch.notes[0].length;
        late = late.min(note.0 / 2);
        note.0 -= late;
        stretch.ahead = Micros(ahead);
        stretch.start.0 += late - ahead;
    }
}

/// Appends `stretch` sung by `voice` with `seed` to `out` at `rate`, at
/// note loudness: one tone gliding from note to note, halfway to each at its
/// start, its approach sized for its first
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
    let mut offset = stretch.ahead;
    // As late as the voice sets in, so do its glides come.
    let reached = GLIDE.0 / 2 - late(seed).0;
    for (i, note) in stretch.notes.iter().enumerate() {
        let first = i == 0;
        steps.push(PitchStep {
            frequency: note.hz,
            end: if first {
                Micros(0)
            } else {
                Micros(offset.0 + reached)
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
        level_over: None,
        first_note: voice.approach_for.unwrap_or(stretch.first),
        slide: if stretch.repeat { 0.0 } else { 1.0 },
    };
    sing(first.hz, offset, voice, &line, seed, rate, scratch, out);
}
