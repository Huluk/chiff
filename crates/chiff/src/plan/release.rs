//! Notes ending as their instrument lets them go: each cut unfaded where
//! its key is let go, its release placed on the next sample.

use std::collections::BTreeMap;

use crate::instrument::InstrumentKind;
use crate::plan::clip::Clip;
use crate::plan::melody::Placed;
use crate::plan::placement::{Placement, Skip};
use crate::plan::rules::coda;
use crate::plan::slurred;
use crate::renderer::MAX_NOTE;
use crate::sound::{Note, Sound};
use crate::time::{Micros, sample_at, samples_for};

/// How long a release fades out where a new stroke on its key ends it; a
/// note without as long between the two keeps its own fade.
pub(crate) const RESTRUCK_FADE: Micros = Micros(10_000);

/// How long after a harp's strings are plucked, as placed, they speak: the
/// finger's touch and half of its slip off the string.
const SPEAKS: Micros = Micros(17_000);

/// How long before a new pluck of its string a harp's note may be let go and
/// still ring on to it: as long as other instruments stop before a repeat.
const REPLUCKED: Micros = Micros(50_000);

/// How long a piano's string goes on under the next stroke of its key, fading out:
/// the hammer takes it over. Without it the keys above D♯6, which have no damper,
/// piled up in quick repeats, up to 7 dB at F♯6.
const TAKEN_OVER: Micros = Micros(80_000);

fn kind(note: &Placed) -> Option<InstrumentKind> {
    match note.clip.sound()? {
        Sound::Note(played) => Some(played.instrument.kind()),
        Sound::Chord(played) => Some(played.instrument.kind()),
        _ => None,
    }
}

/// Whether `note` is a harp's. Its strings ring on until the next speak, and
/// one plucked again until the finger is back on it: what is left of its
/// swing goes on under the new pluck, never silenced for it. By ear: in the
/// recordings of HARPSET a string repeated after 0.3 to 0.4 s is mostly
/// stopped some 0.1 s before, and the sound falls by about 20 dB.
fn plucked(note: &Placed) -> bool {
    kind(note) == Some(InstrumentKind::Harp)
}

/// Whether the release of `note` goes on under a new stroke on its key: a
/// harpsichord's, a piano's, a guitar's and a plucked cello's. Its strings are damped already and
/// fall quickly, and a stroke speaks some ms after its start, a harpsichord's
/// 12: a release faded out up to there left a few ms of silence, heard as an
/// error in playback. Not a strum's, whose chords fade into each other.
fn goes_on_under(note: &Placed) -> bool {
    use InstrumentKind::{Guitar, Harpsichord, Piano, PluckedCello};
    matches!(
        kind(note),
        Some(Harpsichord | Piano | Guitar | PluckedCello)
    ) && !chord(note)
}

fn chord(note: &Placed) -> bool {
    matches!(note.clip.sound(), Some(Sound::Chord(_)))
}

/// The first of the starts `ats`, in order, at which the release of `note`, a
/// guitar's strum or some strings of one, ends: that of the next stroke from its
/// end on. Those before are struck while it rings, on other strings.
fn struck_after(note: &Placed, ats: &[u64]) -> Option<u64> {
    let at = note.placement.at;
    let end = at.saturating_add(note.let_go?.held as u64);
    let next = ats.partition_point(|&start| start < end || start == at);
    ats.get(next).copied()
}

/// `note` of a harp let go later than written: where the next strings speak,
/// or where its own is plucked `again`, and before sample `end`.
fn rung(mut note: Placed, again: Option<u64>, end: Option<u64>, rate: u32) -> Placed {
    let Some(let_go) = &mut note.let_go else {
        return note;
    };
    let at = note.placement.at;
    let written = at.saturating_add(let_go.held as u64);
    let retaken = again.filter(|&a| a <= written.saturating_add(sample_at(REPLUCKED, rate)));
    let until = retaken.unwrap_or(written.saturating_add(sample_at(SPEAKS, rate)));
    // Room for its release where the track fades out.
    let last = end.map_or(u64::MAX, |end| {
        end.saturating_sub(sample_at(RESTRUCK_FADE, rate))
    });
    let until = until.min(last).max(written);
    let_go.held = usize::try_from(until - at).unwrap_or(let_go.held);
    note
}

/// `placed`, in order of their start, with the release of each note of an
/// instrument that has one, in order of theirs; none past sample `end`,
/// where the track ends there. One that its pedal, partly down, leaves ringing ends where
/// that comes up, at the sample `damped` has for it; empty: none.
pub(crate) fn released(
    placed: Vec<Placed>,
    damped: &[Option<u64>],
    rate: u32,
    end: Option<u64>,
) -> Vec<Placed> {
    let again = struck_again(&placed);
    let ats: Vec<u64> = placed.iter().map(|note| note.placement.at).collect();
    let mut out = Vec::with_capacity(2 * placed.len());
    let damped = damped.iter().copied().chain(core::iter::repeat(None));
    for ((note, again), damped) in placed.into_iter().zip(again).zip(damped) {
        let strum = kind(&note) == Some(InstrumentKind::Guitar) && chord(&note);
        let again = if strum {
            struck_after(&note, &ats)
        } else {
            again
        };
        let harp = plucked(&note);
        let (note, until) = if harp {
            (rung(note, again, end, rate), end)
        } else if goes_on_under(&note) {
            (note, end)
        } else {
            (note, again.into_iter().chain(end).min())
        };
        let mut fade = RESTRUCK_FADE;
        let mut until = until.unwrap_or(u64::MAX);
        let ends = again.into_iter().chain(damped).min();
        if let (Some(InstrumentKind::Piano), Some(ends)) = (kind(&note), ends) {
            let taken = ends.saturating_add(sample_at(TAKEN_OVER, rate));
            if taken < until {
                (until, fade) = (taken, TAKEN_OVER);
            }
        }
        match (release(&note, until, fade, rate), again) {
            (Some((held, release)), _) => out.extend([held, release]),
            // Slurred on a string it holds its release, which goes on too.
            (None, Some(_)) if slurred::first_of(&note.clip).is_some() => out.push(note),
            (None, Some(again)) => out.push(stopped(note, again, rate)),
            (None, None) => out.push(note),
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
/// ending at sample `until` at the latest, over `fade` where that cuts it; none where it keeps its fade.
fn release(note: &Placed, until: u64, fade: Micros, rate: u32) -> Option<(Placed, Placed)> {
    let let_go = note.let_go?;
    let kind = kind(note)?;
    let p = &note.placement;
    let held = let_go.held;
    let at = p.at.checked_add(held as u64)?;
    let fade = sample_at(fade, rate);
    if held == 0 || until < at.saturating_add(fade) {
        return None;
    }
    let length = shortest_of(held, rate)?;
    let rendered = Micros(length.0.saturating_add(coda(kind).0));
    if rendered > MAX_NOTE {
        return None;
    }
    let sounding = note.clip.clone().lengthened(rendered);
    let clip = match sounding.sound()? {
        Sound::Chord(_) => sounding.let_go(held),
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
        fade_out: if restruck {
            (fade as usize).min(room)
        } else {
            0
        },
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
