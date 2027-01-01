//! The piano's sustaining pedal: notes held on while it is down.

use core::ops::Range;

use crate::instrument::{InstrumentKind, PianoPedal};
use crate::plan::clip::Clip;
use crate::plan::melody::Placed;
use crate::plan::release::{RESTRUCK_FADE, shortest_of, struck_again};
use crate::plan::rules::render_length;
use crate::renderer::MAX_NOTE;
use crate::sound::{Chord, Note, Sound};
use crate::time::{Micros, sample_at};

/// `placed`, in order of their start, the piano's notes among them held on
/// by the pedal as `marks` move it ([`crate::Track::pedal`]), to sample `end` at the
/// latest, where the track ends there.
pub(crate) fn held_on(
    placed: Vec<Placed>,
    marks: &[(Micros, PianoPedal)],
    rate: u32,
    end: Option<u64>,
) -> Vec<Placed> {
    let down = spans(marks, last_let_go(&placed), rate);
    if down.is_empty() {
        return placed;
    }
    let again = struck_again(&placed);
    placed
        .into_iter()
        .zip(again)
        .map(|(note, again)| {
            let until = again.into_iter().chain(end).min().unwrap_or(u64::MAX);
            pedalled(note, &down, until, rate)
        })
        .collect()
}

/// The sample at which the last key of `placed` is let go.
fn last_let_go(placed: &[Placed]) -> u64 {
    let let_go = |note: &Placed| Some(note.placement.at.saturating_add(note.let_go?.held as u64));
    placed.iter().filter_map(let_go).max().unwrap_or(0)
}

/// The spans of samples over which the pedal is down by `marks`, in order; left
/// down, it comes up at sample `last`.
fn spans(marks: &[(Micros, PianoPedal)], last: u64, rate: u32) -> Vec<Range<u64>> {
    // Those of one time stay in the order given: up and down again there, it is
    // changed.
    let mut marks = marks.to_vec();
    marks.sort_by_key(|&(at, _)| at);
    let mut down = Vec::new();
    let mut since = None;
    for (at, pedal) in marks {
        let at = sample_at(at, rate);
        if pedal.is_down() {
            since = since.or(Some(at));
        } else if let Some(since) = since.take() {
            down.push(since..at);
        }
    }
    down.extend(since.map(|since| since..last));
    down.retain(|span| !span.is_empty());
    down
}

/// `note` held to the end of the span of `down` in which its key is let go,
/// before sample `until`, and played with the pedal down where it is for at
/// least half of that.
fn pedalled(mut note: Placed, down: &[Range<u64>], until: u64, rate: u32) -> Placed {
    let Some(mut let_go) = note.let_go.filter(|_| is_piano(note.clip.sound())) else {
        return note;
    };
    let p = &mut note.placement;
    let released = p.at.saturating_add(let_go.held as u64);
    let lifted = down
        .iter()
        .find(|span| span.start < released && released < span.end)
        .map_or(released, |span| span.end.min(until).max(released));
    let covered: u64 = down
        .iter()
        .map(|span| span.end.min(lifted).saturating_sub(span.start.max(p.at)))
        .sum();
    if covered > 0
        && 2 * covered >= lifted - p.at
        && let Some(sound) = note.clip.sound()
    {
        note.clip = Clip::new(with_pedal(sound.clone()), rate);
    }
    if lifted > released {
        let longer = usize::try_from(lifted - released).unwrap_or(usize::MAX);
        let_go.held = let_go.held.saturating_add(longer);
        let room = usize::try_from(until.saturating_sub(p.at)).unwrap_or(usize::MAX);
        p.count = p.count.saturating_add(longer).min(room);
        p.fade_out = p.fade_out.max(sample_at(RESTRUCK_FADE, rate) as usize);
        let held = shortest_of(let_go.held, rate).unwrap_or(MAX_NOTE);
        note.clip = note
            .clip
            .lengthened(render_length(InstrumentKind::Piano, held));
        note.let_go = Some(let_go);
    }
    note
}

fn is_piano(sound: Option<&Sound>) -> bool {
    match sound {
        Some(Sound::Note(Note { instrument, .. }) | Sound::Chord(Chord { instrument, .. })) => {
            instrument.kind() == InstrumentKind::Piano
        }
        _ => false,
    }
}

/// `sound`, a piano's, with the pedal down.
fn with_pedal(mut sound: Sound) -> Sound {
    if let Sound::Note(Note { pedal, .. }) | Sound::Chord(Chord { pedal, .. }) = &mut sound {
        *pedal = PianoPedal::DOWN;
    }
    sound
}
