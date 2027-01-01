//! `LivePlayer::play` and `LivePlayer::fill` leave the allocator alone.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use chiff::{Instrument, Live, LiveEvent, LiveNote, Piano, PianoPedal, Session};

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
