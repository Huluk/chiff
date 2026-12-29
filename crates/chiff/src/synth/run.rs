//! Runs of an instrument of one note at a time, played as its
//! [`Articulation`] says. Each pitch is rendered once for each attack it
//! speaks with, as a note of its own, and the notes are cut from those
//! and placed: a tongued note quicker than the instrument's own attack as
//! its start going on as the note of its own attack, a slurred note
//! crossfading from the one before.

use crate::math::{self, note_of};
use crate::pitch;
use crate::renderer::MAX_RENDER;
use crate::signal::peak_of;
use crate::sound::{Join, Onset, Step};
use crate::synth::attack_point::NoteStart;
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
}

/// Most of either note a slur's crossfade takes before or after the start
/// of the next.
const SLUR_CROSSFADE_SHARE: f64 = 0.4;

/// How long a note fades out where the next begins.
const SEQUENCE_RELEASE: Micros = Micros(50_000);

/// A note of a run or a line: at `hz` from `start` for `length`,
/// joined by `join`, its layers apart from those of another `seed` or
/// `emphasis`.
#[derive(Clone, Copy)]
pub(crate) struct LineNote {
    pub(crate) hz: f64,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    pub(crate) seed: u64,
    pub(crate) emphasis: f64,
}

impl LineNote {
    fn voicing(&self) -> Voicing {
        Voicing {
            hz: self.hz,
            seed: self.seed,
            emphasis: self.emphasis,
        }
    }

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

/// What a rendered note is played as, its attack aside: its pitch, seed and
/// emphasis.
#[derive(Clone, Copy)]
pub(crate) struct Voicing {
    pub(crate) hz: f64,
    pub(crate) seed: u64,
    pub(crate) emphasis: f64,
}

impl Voicing {
    fn bits(self) -> (u64, u64, u64) {
        // 0 and −0 are one emphasis.
        let emphasis = (self.emphasis + 0.0).to_bits();
        (self.hz.to_bits(), self.seed, emphasis)
    }
}

/// A rendered note, and the share of its attack.
type Key = ((u64, u64, u64), u64);

fn key(voicing: Voicing, share: f64) -> Key {
    (voicing.bits(), share.to_bits())
}

/// A note a run renders: a pitch of its own attack (`share` 1), sounding
/// up to `sounds`, or the start alone of a quicker attack, which sounds up
/// to `sounds` where it goes on as the note of its own attack.
pub(crate) struct RunLayer {
    pub(crate) voicing: Voicing,
    pub(crate) share: f64,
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
    /// Where it is let go, which its release starts from if it has one.
    pub(crate) let_go: i64,
}

/// How long a note sounds on after its end, and how long it fades out
/// there: over its release, `closing`, after its end where that has room
/// `before_next`; without, over `join` where it stops; between, over the
/// longer of the two.
pub(crate) fn ending(closing: Micros, before_next: Micros, join: Micros) -> (Micros, Micros) {
    let after = closing.min(before_next);
    if closing.0 > 0 && after == closing {
        (after, closing)
    } else {
        (after, after.max(join))
    }
}

/// How long after its start a note at a pitch, its attack a share of its own, at
/// an emphasis, is heard: how much sooner it starts, to be heard on time.
pub(crate) type Ahead<'a> = &'a dyn Fn(f64, f64, f64) -> Micros;

/// `notes`, each that has an attack started sooner by what `ahead` says, so that
/// it is heard at its written start; the one before stops for it, but keeps half
/// its length. Where that leaves too little time the attack is a quicker one of
/// `quicker`, or else late. A slur crosses at the written start already. The
/// `shares` follow.
fn on_time(
    notes: &[LineNote],
    slurred: &[bool],
    shares: &mut [f64],
    quicker: &[f64],
    ahead: Ahead,
) -> Vec<LineNote> {
    let mut timed = notes.to_vec();
    for k in (0..notes.len()).filter(|&k| !slurred[k]) {
        let note = &notes[k];
        let before = k.checked_sub(1).map(|k| &notes[k]);
        let room = before.map_or(Micros(i64::MAX), |before| {
            Micros(note.start.0 - before.end().0 + before.length.0 / 2)
        });
        let sooner = |share| ahead(note.hz, share, note.emphasis);
        if sooner(shares[k]) > room && !matches!(note.join, Join::Onset(_)) {
            let mut fits = quicker.iter().rev().filter(|&&share| share < shares[k]);
            let quickest = quicker
                .first()
                .map_or(shares[k], |&q| math::min(q, shares[k]));
            shares[k] = fits
                .find(|&&share| sooner(share) <= room)
                .copied()
                .unwrap_or(quickest);
        }
        let sooner = sooner(shares[k]).min(room);
        let start = Micros(note.start.0 - sooner.0);
        timed[k].start = start;
        timed[k].length = Micros(note.length.0 + sooner.0);
        if let Some(before) = k.checked_sub(1).map(|k| &mut timed[k]) {
            let end = before.end().min(start);
            before.length = Micros(end.0 - before.start.0);
        }
    }
    timed
}

/// What a run of `notes` renders and where each sounds, `total` samples
/// at `rate` long, each read at most up to `until`, as `articulation`
/// plays it by an instrument whose own attack at a pitch is `attack_at`;
/// a note with a rest after it, or none, sounds on for `closing`, its
/// release, at most up to the next. `total` and `until` hold the release
/// of the last. With `ahead` each note is heard at its start, else it starts
/// there.
pub(crate) struct RunPlan {
    pub(crate) layers: Vec<RunLayer>,
    pub(crate) notes: Vec<RunNote>,
}

pub(crate) fn plan(
    notes: &[LineNote],
    total: i64,
    until: Micros,
    closing: Micros,
    articulation: &Articulation,
    rate: u32,
    attack_at: impl Fn(f64) -> Micros,
    ahead: Option<Ahead>,
) -> RunPlan {
    let slurred: Vec<bool> = (0..notes.len())
        .map(|k| match notes[k].join {
            Join::Slur => true,
            Join::Onset(_) => false,
            _ => k > 0 && slurs(&notes[k - 1], &notes[k], articulation.slur_limit),
        })
        .collect();
    let mut shares: Vec<f64> = (0..notes.len())
        .map(|k| {
            let note = &notes[k];
            match note.join {
                Join::Onset(Onset::Tongued { attack_fraction }) => attack_fraction,
                Join::Onset(_) => 1.0,
                _ => {
                    let closely = k > 0 && note.start == notes[k - 1].end() && !slurred[k];
                    tongued_share(note.length, attack_at(note.hz), closely, articulation)
                }
            }
        })
        .collect();
    let timed = ahead.map(|ahead| {
        let quicker = articulation.tongued_shares;
        on_time(notes, &slurred, &mut shares, quicker, ahead)
    });
    let notes = timed.as_deref().unwrap_or(notes);
    let endings: Vec<(Micros, Micros)> = notes
        .iter()
        .enumerate()
        .map(|(k, note)| {
            let room = notes.get(k + 1).map_or(Micros(i64::MAX), |next| {
                Micros((next.start.0 - note.end().0).max(0))
            });
            ending(closing, room, SEQUENCE_RELEASE)
        })
        .collect();
    let end_of = |k: usize| Micros(notes[k].end().0.saturating_add(endings[k].0.0));
    let joins: Vec<Option<SlurJoin>> = (0..notes.len())
        .map(|k| {
            slurred[k].then(|| {
                let key = note_of(notes[k].hz).round() as i64;
                slur_join(&notes[k - 1], &notes[k], key, articulation)
            })
        })
        .collect();
    let joined = |k: usize| (joins[k], joins.get(k + 1).copied().flatten());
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
        let to = then.map_or(end_of(k), |join| join.out_to).min(until);
        let from = into.map_or(notes[k].start, |join| join.in_from);
        Micros(to.0.saturating_sub(from.0).max(0) + read)
    };
    let mut longest: Vec<(Key, Voicing, f64, Micros)> = Vec::new();
    for (k, note) in notes.iter().enumerate() {
        let sounds = sounds(k);
        let at = key(note.voicing(), shares[k]);
        match longest.iter_mut().find(|(k, ..)| *k == at) {
            Some((.., before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => longest.push((at, note.voicing(), shares[k], sounds)),
        }
    }
    let goes_on = |share: f64, sounds: Micros| {
        share != 1.0 && sounds.0 > articulation.tongued_start.0 + articulation.tongued_crossfade.0
    };
    let mut own: Vec<((u64, u64, u64), Micros)> = Vec::new();
    for &(_, voicing, share, sounds) in &longest {
        if share != 1.0 && !goes_on(share, sounds) {
            continue;
        }
        match own.iter_mut().find(|(at, _)| *at == voicing.bits()) {
            Some((_, before)) => {
                if sounds > *before {
                    *before = sounds;
                }
            }
            None => own.push((voicing.bits(), sounds)),
        }
    }
    let mut layers: Vec<RunLayer> = Vec::new();
    let mut layer = |voicing: Voicing, share: f64, sounds: Micros| {
        if let Some(at) = layers
            .iter()
            .position(|l| key(l.voicing, l.share) == key(voicing, share))
        {
            return at;
        }
        let sounds = if share == 1.0 {
            own.iter()
                .find(|(at, _)| *at == voicing.bits())
                .map_or(Micros(0), |&(_, sounds)| sounds)
        } else {
            sounds
        };
        layers.push(RunLayer {
            voicing,
            share,
            sounds,
        });
        layers.len() - 1
    };
    let mut by_key: Vec<(Key, usize, Option<usize>)> = Vec::new();
    for &(at, voicing, share, sounds) in &longest {
        let going = goes_on(share, sounds).then(|| layer(voicing, 1.0, sounds));
        by_key.push((at, layer(voicing, share, sounds), going));
    }

    let samples = |time: Micros| (i128::from(time.0) * i128::from(rate) / 1_000_000) as i64;
    let notes = notes
        .iter()
        .enumerate()
        .map(|(k, note)| {
            let at = key(note.voicing(), shares[k]);
            let &(_, layer, own) = by_key.iter().find(|(key, ..)| *key == at).expect("keyed");
            let (into, then) = joined(k);
            let (held, within) = entry(k);
            let let_go = samples(note.end());
            let stops = samples(then.map_or(end_of(k), |join| join.out_to));
            let (after, fade) = endings[k];
            RunNote {
                layer,
                own,
                from: samples(into.map_or(note.start, |join| join.in_from)),
                to: total.min(stops),
                entry: into.map(|_| (samples(held), samples(within))),
                glide: into.map(|join| samples(Micros(join.in_to.0 - join.in_from.0))),
                fade: match then {
                    Some(join) => samples(Micros(join.out_to.0 - join.out_from.0)),
                    // The whole of its release, to the sample.
                    None if after == fade => stops - let_go,
                    None => samples(fade),
                },
                sounds: sounds(k),
                let_go,
            }
        })
        .collect();
    RunPlan { layers, notes }
}

/// The notes of `steps`, and how long they last, the last sounding on for
/// `closing`.
fn line_of(steps: &[Step], closing: Micros) -> (Vec<LineNote>, Micros) {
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
                    emphasis: 0.0,
                });
                at = Micros(at.0 + note.length.0);
            }
            Step::Rest(length) => at = Micros(at.0 + length.0),
        }
    }
    // The last note's release.
    if let Some(last) = notes.last() {
        at = at.max(Micros(last.end().0 + closing.0));
    }
    (notes, at)
}

/// Where the notes of [`render`]'s run are heard, a note at a pitch, its
/// attack a share of its own, `heard_after` its start; one slurred to where
/// the crossfade into it crosses, at its start.
pub(crate) fn attack_points(
    steps: &[Step],
    closing: Micros,
    articulation: &Articulation,
    rate: u32,
    attack_at: impl Fn(f64) -> Micros,
    heard_after: impl Fn(f64, f64) -> Micros,
) -> Vec<NoteStart> {
    let (notes, end) = line_of(steps, closing);
    let total = samples_for(end, rate);
    let plan = plan(
        &notes,
        total,
        end,
        closing,
        articulation,
        rate,
        attack_at,
        None,
    );
    let starts = notes.iter().zip(&plan.notes).map(|(note, planned)| {
        let attacked = planned.entry.is_none();
        let share = plan.layers[planned.layer].share;
        let after = if attacked {
            heard_after(note.hz, share)
        } else {
            Micros(0)
        };
        NoteStart {
            at: Micros(note.start.0 + after.0),
            attacked,
        }
    });
    starts.collect()
}

/// Appends the run of `steps`, already checked, to `out` at `rate`, as
/// `articulation` plays it, by an instrument whose own attack at a pitch
/// is `attack_at` and which renders a note by `render_note`: at a pitch,
/// that long, its attack that share of its own, with `start_only` the
/// start of a longer note; a note sounds on for `closing` after its end.
/// Returns how many samples it appended.
pub(crate) fn render(
    steps: &[Step],
    closing: Micros,
    articulation: &Articulation,
    rate: u32,
    out: &mut Vec<f32>,
    attack_at: impl Fn(f64) -> Micros,
    mut render_note: impl FnMut(f64, Micros, f64, bool, &mut Vec<f32>),
) -> usize {
    let (notes, at) = line_of(steps, closing);
    let total = samples_for(at, rate) as usize;
    let start = out.len();
    out.resize(start + total, 0.0);
    if notes.is_empty() {
        return total;
    }
    let plan = plan(
        &notes,
        total as i64,
        at,
        closing,
        articulation,
        rate,
        attack_at,
        None,
    );
    let rendered: Vec<Vec<f32>> = plan
        .layers
        .iter()
        .map(|layer| {
            let (length, start_only) = if layer.share == 1.0 {
                (past_its_end(layer.sounds), false)
            } else {
                (tongued_length(articulation), true)
            };
            let mut samples = Vec::new();
            render_note(
                layer.voicing.hz,
                length,
                layer.share,
                start_only,
                &mut samples,
            );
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
            *sample = (f64::from(*sample) * gain) as f32;
        }
    }
}

/// Whether `next` joins `before` in a slur where neither says: of
/// another pitch, starting where `before` ends (no rest between), and
/// either shorter than `limit`.
fn slurs(before: &LineNote, next: &LineNote, limit: Micros) -> bool {
    before.hz != next.hz
        && next.start > before.start
        && next.start == before.end()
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
    let off = |share: f64| (wanted / share).ln().abs();
    for &share in shares {
        if off(share) < off(nearest) {
            nearest = share;
        }
    }
    nearest
}

/// Where `next` takes over from `before` in a slur, by the crossfade of
/// `articulation` into the pitch of `key`, shortened where it would take
/// more than [`SLUR_CROSSFADE_SHARE`] of either note.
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

/// How far past where it is cut a note is rendered, so that the fade at
/// the end of every render is not heard.
pub(crate) const CODA: Micros = Micros(80_000);

/// How long a note that `sounds` is rendered: [`CODA`] longer, at most
/// [`MAX_RENDER`].
pub(crate) fn past_its_end(sounds: Micros) -> Micros {
    Micros(sounds.0.saturating_add(CODA.0).min(MAX_RENDER.0))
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
                f64::from(start[i]) * (1.0 - w)
            } else {
                0.0
            };
            (f64::from(own[i]) * w + rest) as f32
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
        mix[i] =
            (f64::from(mix[i]) + f64::from(samples[skip + j as usize]) * level * fading) as f32;
        j += 1;
    }
}
