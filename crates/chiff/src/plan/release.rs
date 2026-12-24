//! Notes ending as their instrument lets them go: each cut unfaded where
//! its key is let go, its release placed on the next sample.

use std::collections::BTreeMap;

use crate::plan::clip::Clip;
use crate::plan::melody::Placed;
use crate::plan::placement::{Placement, Skip};
use crate::plan::rules::coda;
use crate::renderer::MAX_NOTE;
use crate::sound::{Note, Sound};
use crate::time::{Micros, sample_at, samples_for};

/// How long a release fades out where a new stroke on its key ends it; a
/// note without as long between the two keeps its own fade.
pub(crate) const RESTRUCK_FADE: Micros = Micros(10_000);

/// `placed`, in order of their start, with the release of each note of an
/// instrument that has one, in order of theirs; none past sample `end`,
/// where the track ends there.
pub(crate) fn released(placed: Vec<Placed>, rate: u32, end: Option<u64>) -> Vec<Placed> {
    let again = struck_again(&placed);
    let mut out = Vec::with_capacity(2 * placed.len());
    for (note, again) in placed.into_iter().zip(again) {
        let note = match again {
            Some(again) => stopped(note, again, rate),
            None => note,
        };
        let until = again.into_iter().chain(end).min().unwrap_or(u64::MAX);
        match release(&note, until, rate) {
            Some((held, release)) => out.extend([held, release]),
            None => out.push(note),
        }
    }
    out.sort_by_key(|p| p.placement.at);
    out
}

/// `note` sounding to sample `again` at the latest, where its key is struck
/// anew, faded out there.
fn stopped(mut note: Placed, again: u64, rate: u32) -> Placed {
    let p = &mut note.placement;
    let room = usize::try_from(again.saturating_sub(p.at)).unwrap_or(usize::MAX);
    if room < p.count {
        let least = sample_at(RESTRUCK_FADE, rate) as usize;
        (p.count, p.fade_out) = (room, p.fade_out.max(least).min(room));
    }
    note
}

/// Where the key of each of `placed`, in order of their start, is struck
/// next after it, if it is.
pub(crate) fn struck_again(placed: &[Placed]) -> Vec<Option<u64>> {
    // The start of each key's stroke met last, and where it is struck next.
    let mut met: BTreeMap<u8, (u64, Option<u64>)> = BTreeMap::new();
    let mut again: Vec<Option<u64>> = placed
        .iter()
        .rev()
        .map(|note| {
            let (key, at) = (note.let_go?.key, note.placement.at);
            let next = match met.get(&key) {
                Some(&(met, next)) if met == at => next,
                Some(&(met, _)) => Some(met),
                None => None,
            };
            met.insert(key, (at, next));
            next
        })
        .collect();
    again.reverse();
    again
}

/// `note` held unfaded to where it is let go and its release from there,
/// ending at sample `until` at the latest; none where it keeps its fade.
fn release(note: &Placed, until: u64, rate: u32) -> Option<(Placed, Placed)> {
    let let_go = note.let_go?;
    let kind = match note.clip.sound() {
        Sound::Note(played) => played.instrument.kind(),
        Sound::Chord(played) => played.instrument.kind(),
        _ => return None,
    };
    let p = &note.placement;
    let held = let_go.held;
    let at = p.at.checked_add(held as u64)?;
    let fade = sample_at(RESTRUCK_FADE, rate);
    if held == 0 || until < at.saturating_add(fade) {
        return None;
    }
    let length = shortest_of(held, rate)?;
    let rendered = Micros(length.0.saturating_add(coda(kind).0));
    if rendered > MAX_NOTE {
        return None;
    }
    let sounding = note.clip.clone().lengthened(rendered);
    let clip = match sounding.sound() {
        Sound::Chord(chord) => Clip::let_go(chord.clone(), held, rate),
        Sound::Note(played) => Clip::new(
            Sound::Release(Note {
                length,
                ..played.clone()
            }),
            rate,
        ),
        _ => return None,
    };
    let room = usize::try_from(until - at).unwrap_or(usize::MAX);
    let restruck = room < clip.samples();
    let placement = Placement {
        clip: 0,
        at,
        skip: Skip::At(0),
        count: clip.samples().min(room),
        fade_out: if restruck { fade as usize } else { 0 },
        release: true,
        ..p.clone()
    };
    let held = Placed {
        clip: sounding,
        then: None,
        placement: Placement {
            count: held,
            fade_out: 0,
            ..p.clone()
        },
        let_go: note.let_go,
    };
    let release = Placed {
        clip,
        then: None,
        placement,
        let_go: None,
    };
    Some((held, release))
}

/// The shortest time of `samples` at `rate`, so that notes held for as
/// many samples share a release; none past the range of times.
pub(crate) fn shortest_of(samples: usize, rate: u32) -> Option<Micros> {
    let micros = (samples as u128 * 1_000_000).div_ceil(u128::from(rate));
    let time = Micros(i64::try_from(micros).ok()?);
    // Beyond any clip's length the multiplication could wrap.
    (time <= MAX_NOTE && samples_for(time, rate) == samples as i64).then_some(time)
}
