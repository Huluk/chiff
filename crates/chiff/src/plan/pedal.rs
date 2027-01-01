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
/// latest, where the track ends there; and for each the sample at which the pedal
/// comes up that left it ringing partly damped, if it did.
pub(crate) fn held_on(
    placed: Vec<Placed>,
    marks: &[(Micros, PianoPedal)],
    rate: u32,
    end: Option<u64>,
) -> (Vec<Placed>, Vec<Option<u64>>) {
    let marks = Marks::of(marks, last_let_go(&placed), rate);
    let again = struck_again(&placed);
    placed
        .into_iter()
        .zip(again)
        .map(|(note, again)| {
            let until = again.into_iter().chain(end).min().unwrap_or(u64::MAX);
            pedalled(note, &marks, until, rate)
        })
        .unzip()
}

/// The sample at which the last key of `placed` is let go.
fn last_let_go(placed: &[Placed]) -> u64 {
    let let_go = |note: &Placed| Some(note.placement.at.saturating_add(note.let_go?.held as u64));
    placed.iter().filter_map(let_go).max().unwrap_or(0)
}

/// A span of samples over which the pedal is down, and where it goes then.
struct Down {
    span: Range<u64>,
    then: PianoPedal,
}

/// Where the pedal is, in samples.
struct Marks {
    /// In order; those of one time in the order given: up and down again there,
    /// it is changed.
    all: Vec<(u64, PianoPedal)>,
    down: Vec<Down>,
}

impl Marks {
    /// Left down, the pedal comes up at sample `last`.
    fn of(marks: &[(Micros, PianoPedal)], last: u64, rate: u32) -> Marks {
        let mut marks = marks.to_vec();
        marks.sort_by_key(|&(at, _)| at);
        let at = |&(at, pedal)| (sample_at(at, rate), pedal);
        let all: Vec<_> = marks.iter().map(at).collect();
        let mut down = Vec::new();
        let mut since = None;
        for &(at, pedal) in &all {
            if pedal.is_down() {
                since = since.or(Some(at));
            } else if let Some(since) = since.take() {
                let span = since..at;
                down.push(Down { span, then: pedal });
            }
        }
        down.extend(since.map(|since| Down {
            span: since..last,
            then: PianoPedal::UP,
        }));
        down.retain(|down| !down.span.is_empty());
        Marks { all, down }
    }

    /// Where it is as a note is let go at sample `at`: where it has just come up
    /// from down, if it has.
    fn letting_go(&self, at: u64) -> PianoPedal {
        if let Some(down) = self.down.iter().find(|down| down.span.end == at) {
            return down.then;
        }
        let before = self.all.iter().take_while(|mark| mark.0 < at).last();
        before.map_or(PianoPedal::UP, |mark| mark.1)
    }

    /// The first sample from `at` on at which it comes up from `depth` by half of
    /// that or more.
    fn lifted(&self, at: u64, depth: PianoPedal) -> Option<u64> {
        let lifted =
            |mark: &&(u64, PianoPedal)| mark.0 >= at && 2 * mark.1.depth() <= depth.depth();
        self.all.iter().find(lifted).map(|mark| mark.0)
    }
}

/// `note` held to the end of the span in which the pedal is down and its key is let
/// go, before sample `until`, and played with the pedal down where it is for at
/// least half of that; and where the pedal, partly down as it is let go, comes up.
fn pedalled(mut note: Placed, marks: &Marks, until: u64, rate: u32) -> (Placed, Option<u64>) {
    let Some(mut let_go) = note.let_go.filter(|_| is_piano(note.clip.sound())) else {
        return (note, None);
    };
    let p = &mut note.placement;
    let released = p.at.saturating_add(let_go.held as u64);
    let down = || marks.down.iter().map(|down| &down.span);
    let lifted = down()
        .find(|span| span.start < released && released < span.end)
        .map_or(released, |span| span.end.min(until).max(released));
    let covered: u64 = down()
        .map(|span| span.end.min(lifted).saturating_sub(span.start.max(p.at)))
        .sum();
    let depth = marks.letting_go(lifted);
    let pedal = if depth.is_between() {
        Some(depth)
    } else {
        (covered > 0 && 2 * covered >= lifted - p.at).then_some(PianoPedal::DOWN)
    };
    if let (Some(pedal), Some(sound)) = (pedal, note.clip.sound()) {
        note.clip = Clip::new(with_pedal(sound.clone(), pedal), rate);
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
    let damped = depth.is_between().then(|| marks.lifted(lifted, depth));
    (note, damped.flatten())
}

fn is_piano(sound: Option<&Sound>) -> bool {
    match sound {
        Some(Sound::Note(Note { instrument, .. }) | Sound::Chord(Chord { instrument, .. })) => {
            instrument.kind() == InstrumentKind::Piano
        }
        _ => false,
    }
}

/// `sound`, a piano's, with its pedal at `depth`.
fn with_pedal(mut sound: Sound, depth: PianoPedal) -> Sound {
    if let Sound::Note(Note { pedal, .. }) | Sound::Chord(Chord { pedal, .. }) = &mut sound {
        *pedal = depth;
    }
    sound
}
