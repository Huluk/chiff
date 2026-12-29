//! The cello: a string bowed at a pitch (`bow.rs`), as strong at each
//! harmonic as recorded (`strings.rs`), heard through the resonances of the
//! cello's wood (`wood.rs`), at note loudness. A run is one bow after another
//! on the same wood, which rings on through all of them.

use std::collections::BTreeMap;

use crate::instrument::Cello;
use crate::math::note_of;
use crate::sound::{Join, Onset, Step};
use crate::synth::fade_out;
use crate::time::{Micros, samples_for};

mod bow;
pub(crate) mod passage;
mod phrase;
mod recorded;
mod strings;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;
mod wood;

use bow::{Bowed, STAYS_ON, play};
use phrase::lead;
use wood::Wood;

/// How long the string and the wood ring on once the bow has left.
pub(crate) const RELEASE: Micros = Micros(600_000);

/// A note shorter than this, close after another, stays on the same bow.
pub(crate) const SLUR_LIMIT: Micros = Micros(180_000);

/// The attack of a note that follows another at once, its bow turning, against
/// that of one starting from rest.
pub(crate) const TURN: f64 = 0.45;

/// How long a bow of a melody lasts at most where its notes are slurred only for
/// being short; it turns on the strongest of them in its second half.
pub(crate) const LONGEST_BOW: Micros = Micros(2_000_000);

/// After a rest shorter than this a bow set anew on the string goes on as one
/// that turns.
const SHORT_REST: Micros = Micros(100_000);

/// The highest pitch rendered, past the end of the fingerboard.
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    f64::min(4000.0, 0.45 * f64::from(rate))
}

/// How long the bow takes to set the string at `hz` swinging, alone.
pub(crate) fn attack_at(hz: f64) -> Micros {
    Micros::from_millis((95.0 - 1.1 * (note_of(hz) - 36.0)).clamp(50.0, 95.0) as i64)
}

/// How long the string of a note of `cello` at `hz` rings on, in seconds for a
/// fall by a factor of e.
pub(crate) fn rings_at(cello: &Cello, hz: f64) -> f64 {
    strings::string_of(key_on(cello, hz)).rings
}

/// Which note `hz` is on the strings of `cello`, as a MIDI note, fractions
/// included: 57 on the open A string, whatever A4 that is tuned to.
fn key_on(cello: &Cello, hz: f64) -> f64 {
    note_of(hz) - cello.strung
}

/// The `attack` of a note `length` long: a short note speaks sooner.
fn within(attack: Micros, length: Micros) -> Micros {
    Micros(attack.0.min(length.0 / 3))
}

/// Fades out what still rings in the wood at the end of `out`.
fn close(rate: u32, out: &mut [f32]) {
    fade_out(out, samples_for(Micros(20_000), rate) as usize);
}

/// When [`render_note`]'s note, `length` long without its release, is heard to
/// start.
pub(crate) fn attack_point(
    cello: &Cello,
    hz: f64,
    length: Micros,
    share: f64,
    rate: u32,
) -> Micros {
    let attack = within(attack_at(hz).times(share), length);
    let end = samples_for(length, rate) as usize;
    let note = alone(cello, hz, end, attack, 0, rate);
    bow::attack_point(&note, &Wood::new(rate), rate)
}

/// The note at `hz` by itself, bowed for `end` samples, let go there, its bow
/// taking `attack`.
fn alone(cello: &Cello, hz: f64, end: usize, attack: Micros, seed: i64, rate: u32) -> Bowed {
    Bowed {
        hz,
        key: key_on(cello, hz),
        start: 0,
        written: 0,
        end,
        written_end: end,
        slurred: false,
        attack: samples_for(attack, rate) as usize,
        joined: false,
        fresh: true,
        seed,
    }
}

/// Appends the cello's note at `hz`, `length` long with its [`RELEASE`], to
/// `out` at `rate`, its attack `share` of its own; with `start_only` the start
/// of a longer note, cut at `length`. Returns how many samples it appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_note(
    cello: &Cello,
    hz: f64,
    length: Micros,
    share: f64,
    start_only: bool,
    seed: i64,
    rate: u32,
    out: &mut Vec<f32>,
) -> usize {
    let total = samples_for(length, rate) as usize;
    let end = if start_only {
        total
    } else {
        samples_for(Micros((length.0 - RELEASE.0).max(0)), rate) as usize
    };
    let attack = attack_at(hz).times(share);
    let attack = if start_only {
        attack
    } else {
        within(attack, Micros((length.0 - RELEASE.0).max(0)))
    };
    let note = Bowed {
        joined: start_only,
        ..alone(cello, hz, end, attack, seed, rate)
    };
    let start = out.len();
    play(&[note], 1, &[], true, total, cello.vibrato, rate, out);
    if !start_only {
        close(rate, &mut out[start..]);
    }
    total
}

/// The notes of the run of `steps` as the bow of `cello` plays them at `rate`,
/// each heard at its written time, from as many samples before the run's 0 as
/// given; and how long the run is from there, the last of them rung out. A note
/// slurred to the one before stays on its bow, any other turns the bow.
fn bowed(cello: &Cello, steps: &[Step], seed: i64, rate: u32) -> (Vec<Bowed>, usize, usize) {
    let mut notes: Vec<Bowed> = Vec::new();
    let mut at = Micros(0);
    let mut before: Option<(f64, Micros)> = None;
    // The rest since the last note.
    let mut rest = Micros(0);
    let mut rung_out = Micros(0);
    for step in steps {
        let (note, length) = match step {
            Step::Rest(length) => {
                at = Micros(at.0 + length.0);
                rest = Micros(rest.0 + length.0);
                if length.0 > 0 {
                    before = None;
                }
                continue;
            }
            Step::Note(note) => (note, note.length),
        };
        let slurred = match (note.join, before) {
            (Join::Slur, _) => true,
            (Join::Auto, Some((hz, last))) => {
                hz != note.hz && (last < SLUR_LIMIT || length < SLUR_LIMIT)
            }
            _ => false,
        };
        let stays = !notes.is_empty() && rest.0 > 0 && rest.0 as f64 <= STAYS_ON * 1e6;
        let share = match note.join {
            Join::Onset(Onset::Tongued { attack_fraction }) => attack_fraction,
            Join::Onset(Onset::Natural) => 1.0,
            _ if before.is_some() || stays => TURN,
            _ => 1.0,
        };
        let attack = within(attack_at(note.hz).times(share), length);
        let written = samples_for(at, rate) as usize;
        at = Micros(at.0 + length.0);
        rung_out = Micros(at.0 + RELEASE.0);
        if let Some(last) = notes.last_mut() {
            last.joined = before.is_some();
        }
        notes.push(Bowed {
            hz: note.hz,
            key: key_on(cello, note.hz),
            start: written,
            written,
            end: samples_for(at, rate) as usize,
            written_end: samples_for(at, rate) as usize,
            slurred,
            attack: samples_for(attack, rate) as usize,
            joined: false,
            fresh: before.is_none() && !(stays && rest <= SHORT_REST),
            seed: seed.wrapping_add(notes.len() as i64),
        });
        before = Some((note.hz, length));
        rest = Micros(0);
    }
    let lead_in = on_time(&mut notes, rate);
    let length = samples_for(at.max(rung_out), rate) as usize;
    (notes, lead_in, length + lead_in)
}

/// Starts each of `notes` of a run sooner, so that it is heard at its written
/// time: a new bow as it catches the string, a slurred note as the finger is
/// halfway to it. It takes up to half the rest before it, then of the note before,
/// up to half of that. Returns how many samples before the run's 0 the first now
/// starts, which all are moved on by.
fn on_time(notes: &mut [Bowed], rate: u32) -> usize {
    let wood = Wood::new(rate);
    let finger = (bow::FINGER / 2.0 * f64::from(rate)) as usize;
    // Found already, by pitch, attack and length.
    let mut known = BTreeMap::new();
    let ahead: Vec<usize> = notes
        .iter()
        .map(|note| {
            if note.slurred {
                return finger;
            }
            if note.end == note.start {
                return 0;
            }
            let key = (note.hz.to_bits(), note.attack, note.end - note.start);
            let after = known
                .entry(key)
                .or_insert_with(|| bow::attack_point(note, &wood, rate));
            samples_for(*after, rate) as usize
        })
        .collect();
    let lead_in = notes
        .first()
        .map_or(0, |first| ahead[0].saturating_sub(first.start));
    for note in notes.iter_mut() {
        note.start += lead_in;
        note.written += lead_in;
        note.end += lead_in;
        note.written_end += lead_in;
    }
    let mut before: Option<(usize, usize)> = None;
    for (i, ahead) in ahead.into_iter().enumerate() {
        let (start, end) = (notes[i].start, notes[i].end);
        let ahead = match before {
            None => ahead,
            Some((from, to)) => {
                let resting = ahead.min((start - to) / 2);
                let sounding = (ahead - resting).min((to - from) / 2);
                notes[i - 1].end -= sounding;
                resting + sounding
            }
        };
        notes[i].start -= ahead;
        before = Some((start, end));
    }
    lead_in
}

/// Appends the run of `steps`, already checked, to `out` at `rate`; returns
/// how many samples before its 0 it starts.
pub(crate) fn render_run(
    cello: &Cello,
    steps: &[Step],
    seed: i64,
    rate: u32,
    out: &mut Vec<f32>,
) -> usize {
    let (notes, lead_in, total) = bowed(cello, steps, seed, rate);
    let start = out.len();
    let hz: Vec<f64> = notes.iter().map(|note| note.hz).collect();
    let led = lead(&notes, &hz, rate);
    play(
        &notes,
        notes.len(),
        &led,
        true,
        total,
        cello.vibrato,
        rate,
        out,
    );
    close(rate, &mut out[start..]);
    lead_in
}

#[cfg(test)]
mod tests;
