//! `Mixer::fill` and `Mixer::seek` leave the allocator alone.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use chiff::{
    Event, Flute, Instrument, Micros, Part, Pitch, Room, RoomKind, Session, Stereo, Style,
    Timeline, Track, TrackNote,
};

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
    let note = |key, start, length| {
        let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
        Event::Note(TrackNote::new(Pitch::Key(key), start, length))
    };
    let track = Track::new(
        Instrument::Flute(Flute::default()),
        Style::Melody,
        vec![
            note(74, 0, 400),
            note(72, 400, 90),
            note(76, 490, 700),
            note(76, 1190, 650),
        ],
    );
    let part = Part::track(&session, &track).unwrap();
    let mut timeline = Timeline::new(48_000).unwrap();
    timeline.add(part.gain_db(12.0).pan(0.5)).unwrap();
    while timeline.render_next(0).unwrap() {}
    timeline
        .add(Part::audio([0.5; 9000], 48_000).unwrap())
        .unwrap();
    let mut starved = timeline.clone();
    // Of another pitch, as a sound the timeline has would be there already.
    let other = Track::new(track.instrument, Style::Melody, vec![note(79, 0, 400)]);
    let late = Part::track(&session, &other).unwrap();
    starved
        .add(late.at(Micros::from_millis(500)).gain_db(-3.0))
        .unwrap();
    let mut mixer = starved.mixer();
    let mut block = [0.0; 700];
    let before = CALLS.get();
    while mixer.fill(&mut block) > 0 {}
    assert_eq!(CALLS.get(), before);
    assert!(0 < mixer.position() && mixer.position() < 24_000);
    let stereo = timeline.clone().stereo(Stereo::default()).unwrap();
    let church = Room::new(RoomKind::Church);
    for timeline in [
        stereo.clone().room(church).unwrap(),
        timeline.clone().unlimited().room(church).unwrap(),
        stereo.clone(),
        stereo.unlimited(),
        timeline.clone(),
        timeline.unlimited(),
    ] {
        let mut mixer = timeline.mixer();
        let mut block = [0.0; 700];
        let before = CALLS.get();
        assert!(before > 0);
        while mixer.fill(&mut block) > 0 {}
        for sample in [30_000, 0, u64::MAX] {
            mixer.seek(sample);
            mixer.fill(&mut block);
        }
        assert_eq!(CALLS.get(), before);
    }
}
