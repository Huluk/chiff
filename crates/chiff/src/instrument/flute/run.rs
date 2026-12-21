//! The flute's runs: Tontreffer's `SequenceRequest` of the flute
//! (`tone/request.dart`) with its `fluteArticulation`
//! (`instrument/articulation.dart`). Each pitch is rendered once for each
//! attack it speaks with, as a note of its own, and the notes are cut
//! from those and placed: a tongued note quicker than the flute's own
//! attack as its start going on as the note of its own attack, a slurred
//! note crossfading from the one before.

use crate::instrument::Flute;
use crate::math::{self, note_of};
use crate::renderer::Scratch;
use crate::signal::peak_of;
use crate::sound::{Join, Onset, Step};
use crate::synth::loudness::MAX_PEAK;
use crate::synth::rise;
use crate::time::{Micros, samples_for};

use super::{alone, attack_at, render_note};

/// Shortest gap from the end of one note to the start of the next for the
/// next to start a phrase.
const PHRASE_GAP: Micros = Micros(250_000);

/// The attacks of a tongued note following another closely, against the
/// flute's own, from the quickest to the slowest: the tongued notes of the
/// URMP pieces (CC0) and the AMT flute set (CC BY 4.0) rise 0.33 as fast
/// as the flute's own attack below 250 ms and 0.45 from 500 ms.
const TONGUED_SHARES: [f64; 2] = [0.3, 0.45];

/// The attacks of any other note: one starting a phrase, and one slurred
/// to the one before, as a note alone.
const PHRASE_SHARES: [f64; 3] = [0.3, 0.55, 1.0];

/// Where a tongued note of a quicker attack than the flute's own begins to
/// go on as the note of its own attack: past the attack of the flute's
/// own (380 ms at most) and the burst of its breath (over by 490 ms).
const TONGUED_START: Micros = Micros(500_000);

/// How long a tongued note takes over from its start to the note of the
/// flute's own attack.
const TONGUED_CROSSFADE: Micros = Micros(50_000);

/// Longest a note is slurred rather than tongued.
const SLUR_LIMIT: Micros = Micros(120_000);

/// Most of either note a slur's crossfade takes before or after the start
/// of the next.
const SLUR_CROSSFADE_SHARE: f64 = 0.4;

/// How a slurred note takes over from the one before, by the lowest MIDI
/// note it applies from: the one before fades out over the first, the
/// next fades in over the second, the next setting in the third before
/// the one before has gone. Fitted to the AMT set's legato pairs below
/// C5, C5–B5 and from C6.
const SLUR_CROSSFADES: [(i64, Micros, Micros, Micros); 3] = [
    (0, Micros(70_000), Micros(100_000), Micros(70_000)),
    (72, Micros(80_000), Micros(100_000), Micros(70_000)),
    (84, Micros(110_000), Micros(120_000), Micros(60_000)),
];

/// How long a note fades out where the next begins.
const SEQUENCE_RELEASE: Micros = Micros(50_000);

/// How long a note of its own attack is rendered at least, and the
/// longest: Tontreffer's cache lengths, a longer one in whole seconds.
// parity: 40
const STANDARD_NOTE_LENGTH: Micros = Micros(1_600_000);
const MAX_NOTE_LENGTH: Micros = Micros(20_000_000);

/// A note of a run: at `hz` from `start` for `length`, joined by `join`.
struct LineNote {
    hz: f64,
    start: Micros,
    length: Micros,
    join: Join,
}

impl LineNote {
    fn end(&self) -> Micros {
        Micros(self.start.0 + self.length.0)
    }
}

/// Where a note of a slur takes over from the one before: that one fading
/// out from `out_from` to `out_to`, where it stops, and the next sounding
/// from `in_from`, fading in up to `in_to`.
#[derive(Clone, Copy)]
struct SlurJoin {
    out_from: Micros,
    out_to: Micros,
    in_from: Micros,
    in_to: Micros,
}

/// A rendered note of a pitch and attack share.
type Key = (u64, u64);

fn key(hz: f64, share: f64) -> Key {
    (hz.to_bits(), share.to_bits())
}

/// Appends the run of `steps`, already checked, to `out` at `rate`, as
/// `flute` plays it, its random parts drawn from `seed`; returns how
/// many samples it appended.
pub(crate) fn render(
    steps: &[Step],
    flute: &Flute,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let alone = alone(flute.sound);
    let mut notes = Vec::new();
    let mut at = Micros(0);
    for step in steps {
        match step {
            Step::Note(note) => {
                notes.push(LineNote {
                    hz: note.hz,
                    start: at,
                    length: note.length,
                    join: note.join,
                });
                at = Micros(at.0 + note.length.0);
            }
            Step::Rest(length) => at = Micros(at.0 + length.0),
        }
    }
    let total = samples_for(at, rate) as usize;
    let start = out.len();
    out.resize(start + total, 0.0);
    if notes.is_empty() {
        return total;
    }
    let slurred: Vec<bool> = (0..notes.len())
        .map(|k| match notes[k].join {
            Join::Slur => true,
            Join::Onset(_) => false,
            _ => k > 0 && slurs(&notes[k - 1], &notes[k]),
        })
        .collect();
    let shares: Vec<f64> = (0..notes.len())
        .map(|k| {
            let note = &notes[k];
            match note.join {
                Join::Onset(Onset::Tongued { attack_fraction }) => attack_fraction,
                Join::Onset(_) => 1.0,
                _ => {
                    let closely =
                        k > 0 && note.start.0 - notes[k - 1].end().0 < PHRASE_GAP.0 && !slurred[k];
                    tongued_share(note.length, attack_at(note.hz, alone), closely)
                }
            }
        })
        .collect();
    let joins: Vec<Option<SlurJoin>> = (0..notes.len())
        .map(|k| slurred[k].then(|| slur_join(&notes[k - 1], &notes[k])))
        .collect();
    let joined = |k: usize| (joins[k], joins.get(k + 1).copied().flatten());
    let entry = |k: usize| {
        let (hz, share) = (notes[k].hz, shares[k]);
        let held = attack_at(hz, alone).times(share);
        (held, Micros((1e6 / hz).ceil() as i64))
    };

    let mut longest: Vec<(Key, f64, f64, Micros)> = Vec::new();
    for (k, note) in notes.iter().enumerate() {
        let (into, then) = joined(k);
        let read = into.map_or(0, |_| {
            let (from, within) = entry(k);
            from.0 + within.0
        });
        let sounds = Micros(
            then.map_or(note.end(), |join| join.out_to).0
                - into.map_or(note.start, |join| join.in_from).0
                + read,
        );
        let at = key(note.hz, shares[k]);
        match longest.iter_mut().find(|(k, ..)| *k == at) {
            Some((.., before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => longest.push((at, note.hz, shares[k], sounds)),
        }
    }
    let goes_on = |share: f64, sounds: Micros| {
        share != 1.0 && sounds.0 > TONGUED_START.0 + TONGUED_CROSSFADE.0
    };
    let mut own: Vec<(u64, Micros)> = Vec::new();
    for &(_, hz, share, sounds) in &longest {
        if share != 1.0 && !goes_on(share, sounds) {
            continue;
        }
        match own.iter_mut().find(|(at, _)| *at == hz.to_bits()) {
            Some((_, before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => own.push((hz.to_bits(), sounds)),
        }
    }
    let mut layers: Vec<(Key, Vec<f32>)> = Vec::new();
    let mut layer = |hz: f64, share: f64| {
        if layers.iter().any(|(at, _)| *at == key(hz, share)) {
            return;
        }
        let (length, start_only) = if share == 1.0 {
            let sounds = own
                .iter()
                .find(|(at, _)| *at == hz.to_bits())
                .map_or(Micros(0), |&(_, sounds)| sounds);
            let length = if sounds > STANDARD_NOTE_LENGTH {
                whole_seconds(sounds)
            } else {
                STANDARD_NOTE_LENGTH
            };
            (length, false)
        } else {
            (Micros(TONGUED_START.0 + TONGUED_CROSSFADE.0), true)
        };
        let mut samples = Vec::new();
        // parity: 42
        // parity: 44
        render_note(
            hz,
            length,
            flute,
            share,
            start_only,
            seed,
            rate,
            scratch,
            &mut samples,
        );
        layers.push((key(hz, share), samples));
    };
    for &(_, hz, share, sounds) in &longest {
        if goes_on(share, sounds) {
            layer(hz, 1.0);
        }
        layer(hz, share);
    }
    let layer_of = |at: Key| &layers.iter().find(|(k, _)| *k == at).expect("rendered").1;
    let by_note: Vec<(Key, Vec<f32>)> = longest
        .iter()
        .map(|&(at, hz, share, sounds)| {
            let samples = if goes_on(share, sounds) {
                going_on(layer_of(at), layer_of(key(hz, 1.0)), sounds, rate)
            } else {
                layer_of(at).clone()
            };
            (at, samples)
        })
        .collect();

    let mix = &mut out[start..];
    let fade = samples_for(SEQUENCE_RELEASE, rate);
    for (k, note) in notes.iter().enumerate() {
        let at = key(note.hz, shares[k]);
        let samples = &by_note.iter().find(|(key, _)| *key == at).expect("mixed").1;
        let (into, then) = joined(k);
        let from = samples_for(into.map_or(note.start, |join| join.in_from), rate);
        let to = (total as i64).min(samples_for(
            then.map_or(note.end(), |join| join.out_to),
            rate,
        ));
        let skip = into.map_or(0, |_| {
            let (held, within) = entry(k);
            rising_from(samples, samples_for(held, rate), samples_for(within, rate))
        });
        let count = (to - from).max(0).min(samples.len() as i64 - skip as i64);
        let fade = then
            .map_or(fade, |join| {
                samples_for(Micros(join.out_to.0 - join.out_from.0), rate)
            })
            .min(count);
        let (accent, glide) = match into {
            None => (1.0, None),
            Some(join) => (
                0.0,
                Some(samples_for(Micros(join.in_to.0 - join.in_from.0), rate)),
            ),
        };
        place(mix, samples, skip, from, count, fade, accent, glide);
    }
    let peak = peak_of(mix);
    if peak > MAX_PEAK {
        let gain = MAX_PEAK / peak;
        for sample in mix.iter_mut() {
            // parity: 41
            *sample = (f64::from(*sample) * gain) as f32;
        }
    }
    total
}

/// Whether `next` joins `before` in a slur where neither says: of
/// another pitch, starting where `before` ends (no rest between), and
/// either shorter than [`SLUR_LIMIT`].
fn slurs(before: &LineNote, next: &LineNote) -> bool {
    before.hz != next.hz
        && next.start > before.start
        && next.start == before.end()
        && (before.length < SLUR_LIMIT || next.length < SLUR_LIMIT)
}

/// The share of its own `attack` a note `length` long speaks with: half
/// its length, as the nearest on a log scale of [`TONGUED_SHARES`] where
/// it follows another `closely`, else of [`PHRASE_SHARES`].
fn tongued_share(length: Micros, attack: Micros, closely: bool) -> f64 {
    let shares: &[f64] = if closely {
        &TONGUED_SHARES
    } else {
        &PHRASE_SHARES
    };
    let wanted = if attack.0 > 0 {
        length.0 as f64 / 2.0 / attack.0 as f64
    } else {
        f64::INFINITY
    };
    let mut nearest = shares[shares.len() - 1];
    if wanted >= nearest {
        return nearest;
    }
    if wanted <= shares[0] {
        return shares[0];
    }
    let off = |share: f64| math::ln(wanted / share).abs();
    for &share in shares {
        if off(share) < off(nearest) {
            nearest = share;
        }
    }
    nearest
}

/// Where `next` takes over from `before` in a slur, by the crossfade into
/// its pitch, shortened where it would take more than
/// [`SLUR_CROSSFADE_SHARE`] of either note.
fn slur_join(before: &LineNote, next: &LineNote) -> SlurJoin {
    let midi = note_of(next.hz).round() as i64;
    let &(_, fade_out, fade_in, overlap) = SLUR_CROSSFADES
        .iter()
        .rev()
        .find(|&&(lowest, ..)| lowest <= midi)
        .unwrap_or(&SLUR_CROSSFADES[0]);
    let out = fade_out.0 as f64;
    let into = fade_in.0 as f64;
    // parity: 7
    let crossing = out * (out + into - overlap.0 as f64) / (out + into);
    let (out_from, out_to) = (-crossing, out - crossing);
    let in_from = out_to - overlap.0 as f64;
    let in_to = in_from + into;
    let scale = math::min(
        1.0,
        SLUR_CROSSFADE_SHARE
            * math::min(
                before.length.0 as f64 / -math::min(out_from, in_from),
                next.length.0 as f64 / math::max(out_to, in_to),
            ),
    );
    let at = |offset: f64| Micros(next.start.0 + (offset * scale).round() as i64);
    SlurJoin {
        out_from: at(out_from),
        out_to: at(out_to),
        in_from: at(in_from),
        in_to: at(in_to),
    }
}

/// `sounds` in whole seconds, at most [`MAX_NOTE_LENGTH`].
fn whole_seconds(sounds: Micros) -> Micros {
    let seconds = (sounds.0 as f64 / 1e6).ceil() as i64;
    Micros((seconds * 1_000_000).min(MAX_NOTE_LENGTH.0))
}

/// `start`, the start of a tongued note, going on as `own`, the note of
/// the flute's own attack, as far as it `sounds`: the two crossfade, both
/// raised cosines, over [`TONGUED_CROSSFADE`] from [`TONGUED_START`].
fn going_on(start: &[f32], own: &[f32], sounds: Micros, rate: u32) -> Vec<f32> {
    let from = samples_for(TONGUED_START, rate);
    let over = samples_for(TONGUED_CROSSFADE, rate).min(start.len() as i64 - from);
    let length = (own.len() as i64).min(samples_for(sounds, rate) + 1) as usize;
    (0..length)
        .map(|i| {
            let at = i as i64;
            let w = if at < from {
                0.0
            } else if at < from + over {
                rise((at - from) as f64 / over as f64)
            } else {
                1.0
            };
            let rest = if w < 1.0 {
                f64::from(start[i]) * 1.0 * (1.0 - w)
            } else {
                0.0
            };
            // parity: 41
            (f64::from(own[i]) * 1.0 * w + rest) as f32
        })
        .collect()
}

/// The first sample of `samples` from `from` on, up to `within` samples
/// later, where they rise through 0, else `from`.
fn rising_from(samples: &[f32], from: i64, within: i64) -> usize {
    let last = (from + within).min(samples.len() as i64 - 1);
    let mut i = from.max(1);
    while i <= last {
        let k = i as usize;
        if samples[k - 1] < 0.0 && samples[k] >= 0.0 {
            return k;
        }
        i += 1;
    }
    from as usize
}

/// Adds `count` samples of `samples` from `skip` on to `mix` at `at`,
/// times `accent`, rising to 1 over `glide` samples if given, the last
/// `fade` of them faded out: Tontreffer's `NotesMixer`.
#[allow(clippy::too_many_arguments)]
fn place(
    mix: &mut [f32],
    samples: &[f32],
    skip: usize,
    at: i64,
    count: i64,
    fade: i64,
    accent: f64,
    glide: Option<i64>,
) {
    let last = count.min(mix.len() as i64 - at);
    let mut j = (-at).max(0);
    while j < last {
        let left = count - 1 - j;
        let fading = if left < fade {
            rise(left as f64 / fade as f64)
        } else {
            1.0
        };
        let level = match glide {
            None => accent,
            Some(over) if j >= over => 1.0,
            Some(over) => accent + (1.0 - accent) * rise(j as f64 / over as f64),
        };
        let i = (at + j) as usize;
        // parity: 41
        mix[i] = (f64::from(mix[i]) + f64::from(samples[skip + j as usize]) * 1.0 * level * fading)
            as f32;
        j += 1;
    }
}
