//! The piano's sustaining pedal: notes held on while it is down.

use core::ops::Range;

use crate::instrument::{Instrument, InstrumentKind, PianoPedal};
use crate::plan::clip::Clip;
use crate::plan::melody::Placed;
use crate::plan::release::{RESTRUCK_FADE, shortest_of, struck_again};
use crate::plan::rules::render_length;
use crate::renderer::MAX_NOTE;
use crate::sound::{Chord, Note, Sound};
use crate::time::{Micros, sample_at};

/// `placed`, in order of their start, the piano's notes among them held on
/// by the pedal, down over `spans` of time, to sample `end` at the latest,
/// where the track ends there.
pub(crate) fn held_on(
    placed: Vec<Placed>,
    spans: &[(Micros, Micros)],
    rate: u32,
    end: Option<u64>,
) -> Vec<Placed> {
    let down = joined(spans, rate);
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

/// `spans` in samples and in order, those that overlap as one.
fn joined(spans: &[(Micros, Micros)], rate: u32) -> Vec<Range<u64>> {
    let mut spans: Vec<_> = spans
        .iter()
        .map(|&(from, to)| sample_at(from, rate)..sample_at(to, rate))
        .filter(|span| !span.is_empty())
        .collect();
    spans.sort_by_key(|span| span.start);
    let mut down: Vec<Range<u64>> = Vec::new();
    for span in spans {
        match down.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => down.push(span),
        }
    }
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

fn with_pedal(mut sound: Sound) -> Sound {
    if let Sound::Note(Note { instrument, .. }) | Sound::Chord(Chord { instrument, .. }) =
        &mut sound
        && let Instrument::Piano(piano) = instrument
    {
        piano.pedal = PianoPedal::Down;
    }
    sound
}
