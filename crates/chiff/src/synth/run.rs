//! Runs of an instrument of one note at a time, played as its
//! [`Articulation`] says. Each pitch is rendered once for each attack it
//! speaks with, as a note of its own, and the notes are cut from those
//! and placed: a tongued note quicker than the instrument's own attack as
//! its start going on as the note of its own attack, a slurred note
//! crossfading from the one before.

use std::collections::BTreeMap;

use crate::math::{self, note_of};
use crate::pitch;
use crate::signal::peak_of;
use crate::sound::{Join, Onset, Step};
use crate::synth::loudness::MAX_PEAK;
use crate::synth::rise;
use crate::time::{Micros, samples_for};

/// How a player parts and joins the notes of a run: the attacks of a
/// tongued note against the instrument's own, where its start goes on as
/// the note of its own attack, which notes are slurred and how, and how
/// long a note of its own attack is rendered at least.
pub(crate) struct Articulation {
    /// The attacks of a tongued note following another closely, against
    /// the instrument's own, from the quickest to the slowest.
    pub(crate) tongued_shares: &'static [f64],
    /// The attacks of any other note: one starting a phrase, and one
    /// slurred to the one before, as a note alone.
    pub(crate) phrase_shares: &'static [f64],
    /// Where a tongued note of a quicker attack than the instrument's own
    /// begins to go on as the note of its own attack.
    pub(crate) tongued_start: Micros,
    /// How long a tongued note takes over from its start to the note of
    /// the instrument's own attack.
    pub(crate) tongued_crossfade: Micros,
    /// Longest a note is slurred rather than tongued.
    pub(crate) slur_limit: Micros,
    /// How a slurred note takes over from the one before, by the lowest
    /// key it applies from: the one before fades out over the
    /// first, the next fades in over the second, the next setting in the
    /// third before the one before has gone.
    pub(crate) slur_crossfades: &'static [(pitch::Key, Micros, Micros, Micros)],
    /// How long a note of its own attack is rendered at least; a longer
    /// one in whole seconds.
    // parity: 40
    pub(crate) shortest_layer: Micros,
}

/// Most of either note a slur's crossfade takes before or after the start
/// of the next.
const SLUR_CROSSFADE_SHARE: f64 = 0.4;

/// How long a note fades out where the next begins.
const SEQUENCE_RELEASE: Micros = Micros(50_000);

/// How long a note of a part fades out at least where its release ends
/// at the start of the next (Tontreffer's `lineCrossfade`).
const LINE_CROSSFADE: Micros = Micros(10_000);

/// How a line's notes are parted and joined: as a run or a melody, one
/// after another, a rest parting them; or as a part, as written
/// (Tontreffer's `TrackRequest`), each sounding its release past its end
/// up to the next start, a note at most `touching` after the one before
/// slurred to it and one less than `gap` after it following it closely.
#[derive(Clone, Copy)]
pub(crate) enum Phrasing {
    Sequence,
    Part { touching: Micros, gap: Micros },
}

impl Phrasing {
    fn touching(self) -> Micros {
        match self {
            Phrasing::Sequence => Micros(0),
            Phrasing::Part { touching, .. } => touching,
        }
    }

    fn closely(self, before: &LineNote, next: &LineNote) -> bool {
        match self {
            Phrasing::Sequence => next.start == before.end(),
            Phrasing::Part { gap, .. } => next.start.0 - before.end().0 < gap.0,
        }
    }

    /// Where each of `notes` stops and how long it fades out there, but for
    /// slurs.
    fn ends(self, notes: &[LineNote]) -> Vec<(Micros, Micros)> {
        let Phrasing::Part { .. } = self else {
            return notes.iter().map(|n| (n.end(), SEQUENCE_RELEASE)).collect();
        };
        let mut starts: Vec<Micros> = notes.iter().map(|n| n.start).collect();
        starts.sort();
        let mut ends: Vec<(Micros, Micros)> = notes
            .iter()
            .map(|n| {
                let written = n.end();
                let released = Micros(written.0.saturating_add(SEQUENCE_RELEASE.0));
                let next = starts.get(starts.partition_point(|&s| s < written));
                let end = next.filter(|&&s| s < released).map_or(released, |&s| s);
                let sounds = Micros(end.0 - written.0);
                let fade = if sounds >= SEQUENCE_RELEASE {
                    SEQUENCE_RELEASE
                } else {
                    sounds.max(LINE_CROSSFADE)
                };
                (end, fade)
            })
            .collect();
        let mut last = BTreeMap::new();
        for (k, note) in notes.iter().enumerate() {
            if let Some(before) = last.insert(note.hz.to_bits(), k)
                && note.start <= ends[before].0
            {
                ends[before] = (note.start, SEQUENCE_RELEASE);
            }
        }
        ends
    }

    /// How long a line of notes ending at `end` sounds.
    pub(crate) fn length(self, end: Micros) -> Micros {
        match self {
            Phrasing::Sequence => end,
            Phrasing::Part { .. } => Micros(end.0.saturating_add(SEQUENCE_RELEASE.0)),
        }
    }
}

/// The longest a note of its own attack is rendered.
// parity: 40
const MAX_NOTE_LENGTH: Micros = Micros(20_000_000);

/// A note of a run or a line: at `hz` from `start` for `length`,
/// joined by `join`, its layers apart from those of another `seed`.
#[derive(Clone, Copy)]
pub(crate) struct LineNote {
    pub(crate) hz: f64,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    pub(crate) seed: u64,
}

impl LineNote {
    fn end(&self) -> Micros {
        Micros(self.start.0.saturating_add(self.length.0))
    }
}

/// Where a note of a slur takes over from the one before: that one fading
/// out from `out_from` to `out_to`, where it stops, and the next sounding
/// from `in_from`, fading in up to `in_to`.
#[derive(Clone, Copy)]
pub(crate) struct SlurJoin {
    pub(crate) out_from: Micros,
    pub(crate) out_to: Micros,
    pub(crate) in_from: Micros,
    pub(crate) in_to: Micros,
}

/// A rendered note of a pitch, attack share and seed.
type Key = (u64, u64, u64);

fn key(hz: f64, share: f64, seed: u64) -> Key {
    (hz.to_bits(), share.to_bits(), seed)
}

/// A note a run renders: a pitch of its own attack (`share` 1), sounding
/// up to `sounds`, or the start alone of a quicker attack, which sounds up
/// to `sounds` where it goes on as the note of its own attack.
pub(crate) struct RunLayer {
    pub(crate) hz: f64,
    pub(crate) share: f64,
    pub(crate) seed: u64,
    pub(crate) sounds: Micros,
}

/// Where a note of a run sounds, in samples of the run: its `layer` from
/// `from` to `to`, going on as the layer `own` if given; read from its
/// slur's `entry` (where its held level starts, a period to find a rising
/// zero crossing in) where slurred to, rising from 0 over `glide`; its
/// last `fade` faded out; `sounds` the length of its layer it reads.
pub(crate) struct RunNote {
    pub(crate) layer: usize,
    pub(crate) own: Option<usize>,
    pub(crate) from: i64,
    pub(crate) to: i64,
    pub(crate) entry: Option<(i64, i64)>,
    pub(crate) glide: Option<i64>,
    pub(crate) fade: i64,
    pub(crate) sounds: Micros,
}

/// What a run of `notes` renders and where each sounds, `total` samples
/// at `rate` long, each read at most up to `until`, as `articulation`
/// plays it by an instrument whose own attack at a pitch is `attack_at`.
pub(crate) struct RunPlan {
    pub(crate) layers: Vec<RunLayer>,
    pub(crate) notes: Vec<RunNote>,
}

pub(crate) fn plan(
    notes: &[LineNote],
    phrasing: Phrasing,
    total: i64,
    until: Micros,
    articulation: &Articulation,
    rate: u32,
    attack_at: impl Fn(f64) -> Micros,
) -> RunPlan {
    let slurred: Vec<bool> = (0..notes.len())
        .map(|k| match notes[k].join {
            Join::Slur => true,
            Join::Onset(_) => false,
            _ => {
                k > 0
                    && slurs(
                        &notes[k - 1],
                        &notes[k],
                        articulation.slur_limit,
                        phrasing.touching(),
                    )
            }
        })
        .collect();
    let shares: Vec<f64> = (0..notes.len())
        .map(|k| {
            let note = &notes[k];
            match note.join {
                Join::Onset(Onset::Tongued { attack_fraction }) => attack_fraction,
                Join::Onset(_) => 1.0,
                _ => {
                    let closely = k > 0 && phrasing.closely(&notes[k - 1], note) && !slurred[k];
                    tongued_share(note.length, attack_at(note.hz), closely, articulation)
                }
            }
        })
        .collect();
    let joins: Vec<Option<SlurJoin>> = (0..notes.len())
        .map(|k| {
            slurred[k].then(|| {
                let key = note_of(notes[k].hz).round() as i64;
                slur_join(&notes[k - 1], &notes[k], key, articulation)
            })
        })
        .collect();
    let joined = |k: usize| (joins[k], joins.get(k + 1).copied().flatten());
    let ends = phrasing.ends(notes);
    let entry = |k: usize| {
        let (hz, share) = (notes[k].hz, shares[k]);
        let held = attack_at(hz).times(share);
        (held, Micros((1e6 / hz).ceil() as i64))
    };

    let sounds = |k: usize| {
        let (into, then) = joined(k);
        let read = into.map_or(0, |_| {
            let (from, within) = entry(k);
            from.0 + within.0
        });
        let to = then.map_or(ends[k].0, |join| join.out_to).min(until);
        let from = into.map_or(notes[k].start, |join| join.in_from);
        Micros(to.0.saturating_sub(from.0).max(0) + read)
    };
    let mut longest: Vec<(Key, f64, f64, u64, Micros)> = Vec::new();
    for (k, note) in notes.iter().enumerate() {
        let sounds = sounds(k);
        let at = key(note.hz, shares[k], note.seed);
        match longest.iter_mut().find(|(k, ..)| *k == at) {
            Some((.., before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => longest.push((at, note.hz, shares[k], note.seed, sounds)),
        }
    }
    let goes_on = |share: f64, sounds: Micros| {
        share != 1.0 && sounds.0 > articulation.tongued_start.0 + articulation.tongued_crossfade.0
    };
    let mut own: Vec<((u64, u64), Micros)> = Vec::new();
    for &(_, hz, share, seed, sounds) in &longest {
        if share != 1.0 && !goes_on(share, sounds) {
            continue;
        }
        match own.iter_mut().find(|(at, _)| *at == (hz.to_bits(), seed)) {
            Some((_, before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => own.push(((hz.to_bits(), seed), sounds)),
        }
    }
    let mut layers: Vec<RunLayer> = Vec::new();
    let mut layer = |hz: f64, share: f64, seed: u64, sounds: Micros| {
        if let Some(at) = layers
            .iter()
            .position(|l| key(l.hz, l.share, l.seed) == key(hz, share, seed))
        {
            return at;
        }
        let sounds = if share == 1.0 {
            own.iter()
                .find(|(at, _)| *at == (hz.to_bits(), seed))
                .map_or(Micros(0), |&(_, sounds)| sounds)
        } else {
            sounds
        };
        layers.push(RunLayer {
            hz,
            share,
            seed,
            sounds,
        });
        layers.len() - 1
    };
    let mut by_key: Vec<(Key, usize, Option<usize>)> = Vec::new();
    for &(at, hz, share, seed, sounds) in &longest {
        let going = goes_on(share, sounds).then(|| layer(hz, 1.0, seed, sounds));
        by_key.push((at, layer(hz, share, seed, sounds), going));
    }

    let samples = |time: Micros| (i128::from(time.0) * i128::from(rate) / 1_000_000) as i64;
    let notes = notes
        .iter()
        .enumerate()
        .map(|(k, note)| {
            let at = key(note.hz, shares[k], note.seed);
            let &(_, layer, own) = by_key.iter().find(|(key, ..)| *key == at).expect("keyed");
            let (into, then) = joined(k);
            let (held, within) = entry(k);
            RunNote {
                layer,
                own,
                from: samples(into.map_or(note.start, |join| join.in_from)),
                to: total.min(samples(then.map_or(ends[k].0, |join| join.out_to))),
                entry: into.map(|_| (samples(held), samples(within))),
                glide: into.map(|join| samples(Micros(join.in_to.0 - join.in_from.0))),
                fade: then.map_or(samples(ends[k].1), |join| {
                    samples(Micros(join.out_to.0 - join.out_from.0))
                }),
                sounds: sounds(k),
            }
        })
        .collect();
    RunPlan { layers, notes }
}

/// Appends the run of `steps`, already checked, to `out` at `rate`, as
/// `articulation` plays it, by an instrument whose own attack at a pitch
/// is `attack_at` and which renders a note by `render_note`: at a pitch,
/// that long, its attack that share of its own, with `start_only` the
/// start of a longer note; returns how many samples it appended.
pub(crate) fn render(
    steps: &[Step],
    articulation: &Articulation,
    rate: u32,
    out: &mut Vec<f32>,
    attack_at: impl Fn(f64) -> Micros,
    mut render_note: impl FnMut(f64, Micros, f64, bool, &mut Vec<f32>),
) -> usize {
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
                    seed: 0,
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
    let plan = plan(
        &notes,
        Phrasing::Sequence,
        total as i64,
        at,
        articulation,
        rate,
        attack_at,
    );
    let rendered: Vec<Vec<f32>> = plan
        .layers
        .iter()
        .map(|layer| {
            let (length, start_only) = if layer.share == 1.0 {
                (own_length(articulation, layer.sounds), false)
            } else {
                (tongued_length(articulation), true)
            };
            let mut samples = Vec::new();
            render_note(layer.hz, length, layer.share, start_only, &mut samples);
            samples
        })
        .collect();
    let mut going: Vec<Option<Vec<f32>>> = vec![None; rendered.len()];
    for note in &plan.notes {
        if let Some(own) = note.own
            && going[note.layer].is_none()
        {
            going[note.layer] = Some(going_on(
                &rendered[note.layer],
                &rendered[own],
                plan.layers[note.layer].sounds,
                articulation,
                rate,
            ));
        }
    }

    let mix = &mut out[start..];
    for note in &plan.notes {
        let samples = going[note.layer]
            .as_deref()
            .unwrap_or(&rendered[note.layer]);
        let skip = note
            .entry
            .map_or(0, |(held, within)| rising_from(samples, held, within));
        let count = (note.to - note.from)
            .max(0)
            .min(samples.len() as i64 - skip as i64);
        let fade = note.fade.min(count);
        let accent = if note.glide.is_some() { 0.0 } else { 1.0 };
        place(
            mix, samples, skip, note.from, count, fade, accent, note.glide,
        );
    }
    hold_peak(mix);
    total
}

/// How long a note of its own attack that `sounds` is rendered.
pub(crate) fn own_length(articulation: &Articulation, sounds: Micros) -> Micros {
    if sounds > articulation.shortest_layer {
        whole_seconds(sounds)
    } else {
        articulation.shortest_layer
    }
}

/// How long the start alone of a tongued note is rendered.
pub(crate) fn tongued_length(articulation: &Articulation) -> Micros {
    Micros(articulation.tongued_start.0 + articulation.tongued_crossfade.0)
}

/// Scales `mix` down to a peak of [`MAX_PEAK`] where it goes above.
pub(crate) fn hold_peak(mix: &mut [f32]) {
    let peak = peak_of(mix);
    if peak > MAX_PEAK {
        let gain = MAX_PEAK / peak;
        for sample in mix.iter_mut() {
            // parity: 41
            *sample = (f64::from(*sample) * gain) as f32;
        }
    }
}

/// Whether `next` joins `before` in a slur where neither says: of
/// another pitch, starting after its start and at most `touching` after
/// its end, and either shorter than `limit`.
fn slurs(before: &LineNote, next: &LineNote, limit: Micros, touching: Micros) -> bool {
    before.hz != next.hz
        && next.start > before.start
        && next.start.0 - before.end().0 <= touching.0
        && (before.length < limit || next.length < limit)
}

/// The share of its own `attack` a note `length` long speaks with: half
/// its length, as the nearest on a log scale of its tongued shares where
/// it follows another `closely`, else of its phrase shares, as
/// `articulation` has them.
pub(crate) fn tongued_share(
    length: Micros,
    attack: Micros,
    closely: bool,
    articulation: &Articulation,
) -> f64 {
    let shares = if closely {
        articulation.tongued_shares
    } else {
        articulation.phrase_shares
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

/// Where `next` takes over from `before` in a slur, by the crossfade of
/// `articulation` into the pitch of `key`, shortened where it would take more than
/// [`SLUR_CROSSFADE_SHARE`] of either note.
pub(crate) fn slur_join(
    before: &LineNote,
    next: &LineNote,
    key: i64,
    articulation: &Articulation,
) -> SlurJoin {
    let crossfades = articulation.slur_crossfades;
    let &(_, fade_out, fade_in, overlap) = crossfades
        .iter()
        .rev()
        .find(|&&(lowest, ..)| i64::from(lowest.midi()) <= key)
        .unwrap_or(&crossfades[0]);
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
    let at = |offset: f64| Micros(next.start.0.saturating_add((offset * scale).round() as i64));
    SlurJoin {
        out_from: at(out_from),
        out_to: at(out_to),
        in_from: at(in_from),
        in_to: at(in_to),
    }
}

/// `sounds` in whole seconds, at most [`MAX_NOTE_LENGTH`].
pub(crate) fn whole_seconds(sounds: Micros) -> Micros {
    let seconds = (sounds.0 as f64 / 1e6).ceil() as i64;
    Micros((seconds * 1_000_000).min(MAX_NOTE_LENGTH.0))
}

/// `start`, the start of a tongued note, going on as `own`, the note of
/// the instrument's own attack, as far as it `sounds`: the two crossfade,
/// both raised cosines, over the tongued crossfade of `articulation` from
/// its tongued start.
fn going_on(
    start: &[f32],
    own: &[f32],
    sounds: Micros,
    articulation: &Articulation,
    rate: u32,
) -> Vec<f32> {
    let from = samples_for(articulation.tongued_start, rate);
    let over = samples_for(articulation.tongued_crossfade, rate).min(start.len() as i64 - from);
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
/// `fade` of them faded out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn place(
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
