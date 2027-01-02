//! `LivePlayer::play` and `LivePlayer::fill` leave the allocator alone.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use chiff::{Flute, Guitar, Instrument, Live, LiveEvent, LiveNote, Piano, PianoPedal, Session};

struct Counting;

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn allocates_nothing() {
    let session = Session::new(48_000).unwrap();
    let piano = Instrument::Piano(Piano::default());
    let (live, mut player) = Live::new(&session, &piano).unwrap();
    let mut block = [0.0; 480];
    let mut heard = false;
    // Notes started, held on into longer renders, struck again, let go, and
    // their samples given back.
    for turn in 0..700 {
        let before = CALLS.get();
        match turn {
            0 => (48..60).for_each(|key| player.play(LiveEvent::On(LiveNote::new(key)))),
            20 => player.play(LiveEvent::Pedal(PianoPedal::DOWN)),
            30 => player.play(LiveEvent::On(LiveNote::new(50).gain_db(-3.0))),
            40 => player.play(LiveEvent::Off(50)),
            450 => player.play(LiveEvent::Gain(-6.0)),
            500 => player.play(LiveEvent::Pedal(PianoPedal::UP)),
            550 => player.play(LiveEvent::AllOff),
            _ => {}
        }
        player.fill(&mut block);
        heard |= block.iter().any(|sample| *sample != 0.0);
        assert_eq!(CALLS.get(), before, "in turn {turn}");
        for _ in 0..12 {
            live.render_next().unwrap();
        }
    }
    assert!(heard && player.is_silent());
}

#[test]
fn slurs_allocate_nothing() {
    let session = Session::new(48_000).unwrap();
    let flute = Instrument::Flute(Flute::default());
    let (live, mut player) = Live::new(&session, &flute).unwrap();
    while !live.ready() {
        live.render_next().unwrap();
    }
    let mut block = [0.0; 480];
    let mut heard = false;
    for turn in 0..500 {
        let before = CALLS.get();
        match turn {
            0 => player.play(LiveEvent::On(LiveNote::new(60))),
            // A trill, then a long note.
            20..100 if turn % 10 == 0 => player.play(LiveEvent::On(LiveNote::new(62))),
            20..100 if turn % 10 == 5 => player.play(LiveEvent::Off(62)),
            400 => player.play(LiveEvent::Off(60)),
            420 => player.play(LiveEvent::Slurs(false)),
            _ => {}
        }
        player.fill(&mut block);
        heard |= block.iter().any(|sample| *sample != 0.0);
        assert_eq!(CALLS.get(), before, "in turn {turn}");
        live.render_next().unwrap();
    }
    assert!(heard && player.is_silent());
}

#[test]
fn strings_slurred_on_allocate_nothing() {
    let session = Session::new(48_000).unwrap();
    let guitar = Instrument::Guitar(Guitar::default());
    let (live, mut player) = Live::new(&session, &guitar).unwrap();
    while !live.ready() {
        live.render_next().unwrap();
    }
    let mut block = [0.0; 480];
    let mut heard = false;
    for turn in 0..600 {
        let before = CALLS.get();
        match turn {
            0 => player.play(LiveEvent::Slurs(true)),
            1 => player.play(LiveEvent::On(LiveNote::new(64))),
            // A trill, a long note, and a slur nobody renders in time.
            20..100 if turn % 10 == 0 => player.play(LiveEvent::On(LiveNote::new(66))),
            20..100 if turn % 10 == 5 => player.play(LiveEvent::Off(66)),
            400 => player.play(LiveEvent::On(LiveNote::new(66))),
            500 => player.play(LiveEvent::AllOff),
            _ => {}
        }
        player.fill(&mut block);
        heard |= block.iter().any(|sample| *sample != 0.0);
        assert_eq!(CALLS.get(), before, "in turn {turn}");
        if !(400..410).contains(&turn) {
            live.render_next().unwrap();
        }
    }
    assert!(heard && player.is_silent());
}
