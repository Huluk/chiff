//! A guitar's notes plucked in step with its ringing strings.

use super::*;
use crate::{GuitarKind, Hand, Part, Timeline};

const RATE: f64 = 48_000.0;

/// The level in dB of what `track` sounds like at `hz`, over 150 ms from `from` µs.
fn level_at(track: &Track, hz: f64, from: i64) -> f64 {
    let mut timeline = Timeline::new(48_000).unwrap();
    timeline
        .add(Part::track(&session(), track).unwrap())
        .unwrap();
    while timeline.render_next(0).unwrap() {}
    let mut sound = vec![0.0; timeline.samples() as usize];
    timeline.mixer().fill(&mut sound);
    let from = (from as f64 * RATE / 1e6) as usize;
    let turn = core::f64::consts::TAU;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &value) in sound[from..from + 7200].iter().enumerate() {
        let window = 0.5 - 0.5 * (turn * i as f64 / 7200.0).cos();
        re += window * f64::from(value) * (turn * hz * i as f64 / RATE).cos();
        im += window * f64::from(value) * (turn * hz * i as f64 / RATE).sin();
    }
    20.0 * (re.hypot(im) / 3600.0).log10()
}

/// `under` ringing for 2 s, unless none, and `over` plucked `at` µs, for 0.5 s.
fn over_ringing(kind: GuitarKind, under: Option<u8>, over: u8, at: i64) -> Track {
    let guitar = Instrument::Guitar(Guitar::default().kind(kind));
    let tune = TrackNote::new(Pitch::Key(over), Micros(at), ms(500));
    let mut events = vec![Event::Note(tune)];
    let bass = |key| TrackNote::new(Pitch::Key(key), ms(100), ms(2000)).hand(Hand::Lower);
    events.extend(under.map(|key| Event::Note(bass(key))));
    Track::new(guitar, Style::Harmony(Lead::Highest), events)
        .note_end(NoteEnd::Release)
        .gain_db(-10.0)
}

/// Unmoved, a note an octave, or an octave and a fifth, over a string that rings
/// lost up to 14 dB of its fundamental, by the ms at which it was plucked.
#[test]
fn a_ringing_string_does_not_cancel_a_note() {
    for kind in [
        GuitarKind::FlatTop,
        GuitarKind::Classical,
        GuitarKind::ArchTop,
    ] {
        for (under, over) in [(48, 60), (43, 55), (45, 64)] {
            let hz = crate::plan::tuning::key_hz(over, 0.0, 440.0);
            for step in 0..8 {
                let at = 600_000 + (step as f64 / 8.0 * 1e6 / hz) as i64;
                let level = |under| level_at(&over_ringing(kind, under, over, at), hz, at + 60_000);
                let (alone, mixed) = (level(None), level(Some(under)));
                assert!(
                    mixed > alone - 1.0,
                    "{kind:?} {over} over {under} at {at}: {mixed:.1}, alone {alone:.1} dB"
                );
            }
        }
    }
}

/// By 2 ms at most, and only where a partial meets.
#[test]
fn a_note_is_moved_little_and_only_where_it_meets_another() {
    let starts = |track: &Track| {
        let plan = session().plan(track).unwrap();
        let notes = plan.placements().iter().filter(|p| !p.release);
        let last = notes.map(|p| p.at).max().unwrap();
        last as i64 - plan.lead_in() as i64
    };
    for step in 0..8 {
        let at = 600_000 + 500 * step;
        let moved = |under, over| {
            let track = |under| over_ringing(GuitarKind::Classical, under, over, at);
            starts(&track(Some(under))) - starts(&track(None))
        };
        assert!(moved(48, 60).abs() <= 97, "{at}");
        assert_eq!(moved(48, 62), 0, "{at}");
    }
}

/// The level in dB of the first 14 ms of the note `to`, after `from` let go as it
/// starts, or alone; with `slurred`, `from` comes by a pull-off.
fn onset(from: Option<u8>, to: u8, length: i64, slurred: bool) -> f64 {
    let note = |key, at, length| TrackNote::new(Pitch::Key(key), Micros(at), Micros(length));
    let at = 200_000 + length;
    let mut events = vec![Event::Note(note(to, at, 400_000))];
    if let Some(from) = from {
        if slurred {
            let last = note(from, at - 160_000, 160_000).join(Join::Slur);
            events.push(Event::Note(note(from + 1, 200_000, length - 160_000)));
            events.push(Event::Note(last.gain_db(7.0)));
        } else {
            events.push(Event::Note(note(from, 200_000, length)));
        }
    }
    let guitar = Guitar::default().kind(GuitarKind::Classical);
    let track = Track::new(Instrument::Guitar(guitar), Style::Melody, events).gain_db(-9.0);
    let mut timeline = Timeline::new(48_000).unwrap();
    let part = Part::track(&session(), &track).unwrap();
    timeline.add(part).unwrap();
    while timeline.render_next(0).unwrap() {}
    let mut sound = vec![0.0; timeline.samples() as usize];
    timeline.mixer().fill(&mut sound);
    let start = timeline.lead_in() as usize + (at as usize + 3_000) * 48 / 1000;
    let part = &sound[start..start + 14 * 48];
    let power: f64 = part.iter().map(|&x| f64::from(x).powi(2)).sum();
    10.0 * (power / part.len() as f64).log10()
}

/// A note on the key of the one before, or a step from it, lost up to 6 dB of its first ms to that string
/// as it was let go, and was heard late.
#[test]
fn a_string_let_go_leaves_no_gap_before_the_next_note() {
    for (from, to) in [(63, 64), (66, 67), (71, 69), (60, 59), (68, 68)] {
        for step in 0..6 {
            let length = 300_000 + 700 * step;
            for slurred in [false, true] {
                let lost =
                    onset(None, to, length, slurred) - onset(Some(from), to, length, slurred);
                assert!(
                    lost < 2.0,
                    "{from} to {to}, {length} µs, {slurred}: {lost:.1}"
                );
            }
        }
    }
}
