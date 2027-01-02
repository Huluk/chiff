//! A voice's melodies: Tontreffer's `VoiceMelody` (`lib/tone/tone_layer.dart`
//! at 9c4d57a1d), a melody sung as legato lines split at rests and
//! notes started anew, each line at note loudness, the sum held to a peak
//! of 0.89.

use super::blend::tail;
use super::model::{Line, attack_point, late, sing};
use super::{Phone, Voice, Vowel};
use crate::instrument::Instrument;
use crate::math;
use crate::plan::legato::{Legato, LegatoKind, Step, StepNote};
use crate::renderer::MAX_RUN;
use crate::renderer::Scratch;
use crate::sound::{Join, Onset};
use crate::synth::glide::PitchStep;
use crate::time::{Micros, sample_from, samples_for};

/// How long a voice takes to glide to the next note of a line (81 ms
/// median in Annotated-VocalSet, 87 ms in vocadito), halfway there at that
/// note's start; a line with no time after it fades out over as long at its end.
pub(crate) const GLIDE: Micros = Micros(80_000);

/// How long a line takes to die away where there is time after it, half of it after its
/// last note's end: near how long singers take at the end of a phrase
/// (`inputs.toml` of the voice's recipe).
const DIES_AWAY: Micros = Micros(300_000);

/// How much earlier a note ends before a repeat of its pitch, so the
/// repeat starts anew: this, times its [`share`].
const REPEAT_GAP: Micros = Micros(50_000);

/// A note shorter than this before or on a repeat of its pitch leaves no time to fade
/// out over [`GLIDE`], break and set in: all three are shorter in its proportion.
const REPEATS_WHOLE: Micros = Micros(400_000);

/// How much of the whole time it takes to start a pitch anew there is between
/// notes `before` and `after` long, 0 to 1.
fn share(before: Micros, after: Micros) -> f64 {
    math::min(1.0, before.min(after).0 as f64 / REPEATS_WHOLE.0 as f64)
}

/// How long a line is sung on through repeats: [`MAX_RUN`], but for what it takes to set in
/// and to fade out.
const LONGEST: Micros = Micros(MAX_RUN.0 - 1_000_000);

/// `share` of `time`.
fn part(time: Micros, share: f64) -> Micros {
    Micros((time.0 as f64 * share).round() as i64)
}

/// `voice` setting in over `share` of its time.
fn setting_in(voice: &Voice, share: f64) -> Voice {
    let mut voice = voice.clone();
    voice.singer.attack = part(voice.singer.attack, share);
    voice
}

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
    /// How much of its usual time it takes to set in, and the release it ends with.
    sets_in: f64,
    release: Micros,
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

/// Appends the line of `steps`, one of [`lines`], sung by `voice` from `seed`, to
/// `out` at `rate`. Returns how many samples before its first note it starts, for
/// this to be heard on time.
pub(crate) fn render_line(
    steps: &[Step],
    voice: &Voice,
    release: Micros,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let sets_in = attack_point(voice, seed);
    let of_one = |_, _| (sets_in, Micros(0));
    let (mut stretches, length) = stretches_of(steps, false, Micros(i64::MAX), of_one);
    let [line] = stretches.as_mut_slice() else {
        unreachable!("a line has no rest, no repeat and no note started anew");
    };
    line.release = release;
    let start = out.len();
    let lead_in = -sample_from(line.start, rate);
    let total = (samples_for(length, rate) + lead_in) as usize + tail(voice, rate);
    sing_stretch(line, voice, seed, rate, scratch, out);
    out.resize(start + total, 0.0);
    lead_in as usize
}

/// A legato line of a melody, for the planner: the `notes` of it, as a run of
/// its own that sounds as the line does in the run of the whole, from `start`,
/// `ahead` of its first note.
pub(crate) struct SungLine {
    pub(crate) start: Micros,
    pub(crate) ahead: Micros,
    pub(crate) notes: usize,
    pub(crate) legato: Legato,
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
    let sets_in = |note, share| {
        let seed = seed(note);
        (attack_point(&setting_in(voice, share), seed), late(seed))
    };
    let (stretches, _) = stretches_of(steps, closes, LONGEST, sets_in);
    let mut first = 0;
    stretches
        .into_iter()
        .map(|stretch| {
            let mut voice = setting_in(voice, stretch.sets_in);
            if stretch.repeat {
                voice = voice.approach_for(Micros(0));
            } else if stretch.first != stretch.notes[0].length {
                voice.approach_for.get_or_insert(stretch.first);
            }
            let steps: Vec<Step> = stretch
                .notes
                .iter()
                .map(|note| {
                    Step::Note(StepNote {
                        hz: note.hz,
                        length: note.length,
                        join: Join::Auto,
                        phone: note.vowel.map(Phone::Vowel),
                    })
                })
                .collect();
            let notes = steps.len();
            let legato = Legato {
                instrument: Instrument::Voice(voice),
                steps,
                seed: seed(first) as u64,
                kind: LegatoKind::Sung {
                    release: stretch.release,
                },
            };
            first += notes;
            SungLine {
                start: stretch.start,
                ahead: stretch.ahead,
                notes,
                legato,
            }
        })
        .collect()
}

/// How long the first of `steps` and those after it last that no line can end before: up to
/// a rest, a note started anew or a repeat of the pitch before.
fn up_to_break(steps: &[Step]) -> Micros {
    let mut length = 0i64;
    let mut before = None;
    for step in steps {
        let Step::Note(note) = step else { break };
        let anew = matches!(note.join, Join::Onset(Onset::Natural));
        if before.is_some_and(|hz| anew || hz == note.hz) {
            break;
        }
        before = Some(note.hz);
        length = length.saturating_add(note.length.0);
    }
    Micros(length)
}

/// The legato lines of `steps` and the run's length: a line ends at a
/// rest; a new one starts after it, and on a note started anew, its pitch
/// approached, or if it repeats the pitch before not approached, the
/// note before ending [`REPEAT_GAP`] early. Other repeats are sung on, unless the line
/// would last over `longest` before it can end again. With `closes`, the last note of
/// a line with a rest after it, or nothing, is longer, and dies away, as
/// [`dying_away`] says, and so may the run be. A line that
/// starts with note k, taking a share s of the usual time, is heard as long after it begins
/// as the first of `sets_in(k, s)` says, silent for the second, and begins that much sooner.
fn stretches_of(
    steps: &[Step],
    closes: bool,
    longest: Micros,
    sets_in: impl Fn(usize, f64) -> (Micros, Micros),
) -> (Vec<Stretch>, Micros) {
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut current: Option<Stretch> = None;
    let mut at = Micros(0);
    for (i, step) in steps.iter().enumerate() {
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
                        if stretch.notes.last().is_some_and(|last| last.hz == note.hz)
                            && (anew
                                || stretch
                                    .sounds()
                                    .0
                                    .saturating_add(up_to_break(&steps[i..]).0)
                                    > longest.0) =>
                    {
                        let before = stretch.notes.last_mut().expect("a note");
                        let share = share(before.length, new.length);
                        before.length = Micros(before.length.0 - part(REPEAT_GAP, share).0);
                        stretch.release = part(GLIDE, share);
                        stretches.extend(current.replace(Stretch {
                            start: at,
                            ahead: Micros(0),
                            first: new.length,
                            notes: vec![new],
                            repeat: true,
                            sets_in: share,
                            release: GLIDE,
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
                            sets_in: 1.0,
                            release: GLIDE,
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
                Some((next, false)) => Micros((next.0 - ends).max(0)),
                None => DIES_AWAY,
            };
            let last = stretch.notes.last_mut().expect("a note");
            let (release, after) = dying_away(last.length, after);
            if after.0 > 0 {
                stretch.release = release;
            }
            last.length = Micros(last.length.0 + after.0);
            at = at.max(Micros(ends.saturating_add(after.0)));
            next = Some((stretch.start, stretch.repeat));
        }
    }
    (stretches, at)
}

/// How long a line takes to die away whose last note is `last` long, `room` before the
/// next line, and how much of that is after the note's end: some of the room stays silent, as
/// for a breath, and at least half the note is sung in full.
fn dying_away(last: Micros, room: Micros) -> (Micros, Micros) {
    let whole = DIES_AWAY.0.min(GLIDE.0.saturating_add(room.0));
    let after = (whole / 2).min(room.0 / 4 * 3);
    let before = (whole - after).min(last.0 / 2);
    (Micros((before + after).max(GLIDE.0)), Micros(after))
}

/// Begins each of `stretches` sooner by how long its voice takes to set in: the
/// one before stops for it, but keeps half its last note. What that leaves too
/// little time for sets in late, its first note as much shorter, by up to half.
fn begin_sooner(stretches: &mut [Stretch], sets_in: impl Fn(usize, f64) -> (Micros, Micros)) {
    let mut first = 0;
    for k in 0..stretches.len() {
        let (Micros(ahead), Micros(silent)) = sets_in(first, stretches[k].sets_in);
        let (before, from) = stretches.split_at_mut(k);
        let stretch = &mut from[0];
        first += stretch.notes.len();
        let mut late = 0;
        if let Some(before) = before.last_mut() {
            // Before a repeat it has stopped already, for the voice to start anew.
            // What of it is silent needs no time.
            let rest = if stretch.repeat {
                silent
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
        release: stretch.release,
        level_over: None,
        first_note: voice.approach_for.unwrap_or(stretch.first),
        slide: if stretch.repeat { 0.0 } else { 1.0 },
    };
    sing(first.hz, offset, voice, &line, seed, rate, scratch, out);
}
