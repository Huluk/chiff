//! A timeline in a room.

use super::*;
use crate::timeline::room::{Reverb, sides};

const KINDS: [RoomKind; 3] = [RoomKind::Small, RoomKind::Hall, RoomKind::Church];

fn small() -> Room {
    Room::new(RoomKind::Small)
}

/// Parts of finished audio and of tracks, one of them off the middle, in a
/// room; `limited` and `stereo` or not.
fn ringing(limited: bool, stereo: bool) -> Timeline {
    let mut timeline = piece().room(small()).unwrap();
    let knocks = wave(3_000, 31, 0.0, &[(0, 400, 0.7), (1_900, 2_100, 0.4)]);
    let knocks = Part::audio(knocks, RATE).unwrap().pan(-0.8);
    timeline.add(knocks.at(Micros(900_000))).unwrap();
    if stereo {
        timeline = timeline.stereo(Stereo::default()).unwrap();
    }
    if limited {
        timeline
    } else {
        timeline.unlimited()
    }
}

fn all(timeline: &Timeline, size: usize) -> Vec<f32> {
    let mut mixer = timeline.mixer();
    let mut out = Vec::new();
    let mut block = vec![1.0; size * timeline.channels()];
    loop {
        let count = mixer.fill(&mut block);
        if count == 0 {
            assert_eq!(mixer.position(), timeline.samples());
            return out;
        }
        out.extend_from_slice(&block[..count]);
    }
}

#[test]
fn gives_the_same_in_a_room_from_any_start() {
    for (limited, stereo) in [(true, false), (true, true), (false, false), (false, true)] {
        let timeline = ringing(limited, stereo);
        let wide = timeline.channels();
        let want = all(&timeline, 48_000);
        assert_eq!(want.len(), timeline.samples() as usize * wide);
        for size in [47, 128, 1024, 5000] {
            assert_eq!(bits(&all(&timeline, size)), bits(&want), "{size}");
        }
        let mut mixer = timeline.mixer();
        for start in [100_000, 10, 1_023, 1_024, 60_000, 63_000, 90_001, 60_000, 0] {
            mixer.seek(start as u64);
            let mut block = vec![0.0; 3000 * wide];
            let (first, second) = block.split_at_mut(1000 * wide);
            mixer.fill(first);
            mixer.fill(second);
            let want = &want[start * wide..][..3000 * wide];
            assert_eq!(bits(&block), bits(want), "from {start}");
        }
    }
}

/// The sum turned down and what comes back of it, added the long way; what has
/// fallen by more than 72 dB the timeline leaves out.
#[test]
fn adds_what_comes_back() {
    let recorded = RoomKind::Small.recorded();
    let (left, right) = sides(recorded, RATE);
    let level = 0.5;
    let room = small().amount(level);
    let dry = 1.0 / (1.0 + level * level * recorded.power()).sqrt();
    // A click at the end of one block and one in the middle of another.
    let clicks = [(1_023, 0.5, 0.0), (5_000, -0.25, 1.0)];
    let mut timeline = Timeline::new(RATE).unwrap().unlimited().room(room).unwrap();
    for (at, size, pan) in clicks {
        let mut samples = vec![0.0; at + 1];
        samples[at] = size;
        let part = Part::audio(samples, RATE).unwrap().pan(pan);
        timeline.add(part).unwrap();
    }
    assert_eq!(timeline.samples() as usize, 5_001 + left.len());
    let came = |tail: &[f64], i: usize| -> f64 {
        let of = |(at, size, _): &(usize, f32, f64)| {
            let gone = i.checked_sub(*at).and_then(|gone| tail.get(gone));
            f64::from(*size) * gone.unwrap_or(&0.0)
        };
        level * dry * clicks.iter().map(of).sum::<f64>()
    };
    let mono = all(&timeline, 4096);
    for (i, &got) in mono.iter().enumerate() {
        let own = clicks.iter().find(|(at, ..)| *at == i);
        let own = own.map_or(0.0, |(_, size, _)| f64::from(*size) * dry);
        let off = f64::from(got) - own - came(&left, i);
        assert!(off.abs() < 1e-5, "{i}: {off}");
    }
    // In stereo the room takes a sound up alike wherever it is panned.
    let stereo = timeline.stereo(Stereo::default()).unwrap();
    let after = 6_000;
    let both = all(&stereo, 4096);
    for (i, got) in both.as_chunks::<2>().0.iter().enumerate().skip(after) {
        for (got, tail) in got.iter().zip([&left, &right]) {
            let want = came(tail, i) / 2f64.sqrt();
            assert!((f64::from(*got) - want).abs() < 1e-5, "{i}");
        }
    }
}

#[test]
fn plays_in_a_room_while_it_renders() {
    let session = Session::new(RATE).unwrap();
    for limited in [true, false] {
        let make = || {
            let timeline = on_demand(&session, &tracks()).room(small()).unwrap();
            if limited {
                timeline
            } else {
                timeline.unlimited()
            }
        };
        let done = make();
        let count = render(&done);
        let want = whole(&done);

        let timeline = make();
        let mut mixer = timeline.mixer();
        let (mut out, mut block, mut short) = (Vec::new(), [1.0; 700], 0);
        loop {
            let ready = timeline.ready(0);
            loop {
                match mixer.fill(&mut block) {
                    0 => break,
                    count => out.extend_from_slice(&block[..count]),
                }
            }
            assert_eq!((out.len() as u64, mixer.position()), (ready, ready));
            short += usize::from(ready < timeline.samples());
            if !timeline.render_next(mixer.position()).unwrap() {
                break;
            }
        }
        assert!(short > 5);
        assert_eq!(bits(&out), bits(&want));

        // From a start, what still rings there is needed too.
        let from = want.len() as u64 - 40_000;
        let timeline = make();
        let mut rendered = 0;
        while timeline.render_next(from).unwrap() {
            rendered += 1;
        }
        assert!(0 < rendered && rendered < count, "{rendered} of {count}");
        assert_eq!(timeline.ready(from), timeline.samples());
        let mut mixer = timeline.mixer();
        mixer.seek(from);
        let mut out = vec![0.0; 40_000];
        assert_eq!(mixer.fill(&mut out), out.len());
        assert_eq!(bits(&out), bits(&want[from as usize..]));
    }
}

#[test]
fn is_in_a_room_only_where_asked_to() {
    let dry = piece();
    let want = whole(&dry);
    let church = Room::new(RoomKind::Church);
    let timeline = dry.clone().room(church).unwrap();
    assert_eq!(timeline.held(), dry.held());
    assert!(timeline.samples() > dry.samples() + 2 * u64::from(RATE));
    assert_ne!(whole(&timeline)[..want.len()], want);
    // Shared, without a part it is empty, and without its room as before.
    let shared = Timeline::sharing(&timeline);
    assert_eq!((shared.samples(), shared.room.is_some()), (0, true));
    let again = timeline.clone().room(church.amount(0.5)).unwrap();
    let tails = [&timeline, &again].map(|timeline| timeline.room.as_ref().unwrap().tail.clone());
    assert!(Arc::ptr_eq(&tails[0], &tails[1]));
    assert_eq!(bits(&whole(&timeline.room(None).unwrap())), bits(&want));

    for amount in [-0.01, 1.01, f64::NAN] {
        let refused = dry.clone().room(church.amount(amount)).unwrap_err();
        assert!(matches!(refused, Error::InvalidRoom { .. }));
    }
    // At 0 the sound is as without a room.
    let none = dry.room(church.amount(0.0)).unwrap();
    assert_eq!(bits(&whole(&none)[..want.len()]), bits(&want));
}

/// How much comes back at several rates, a little less than as recorded, as it
/// swells in.
#[test]
fn gives_back_as_much_as_recorded() {
    for kind in KINDS {
        let recorded = kind.recorded();
        for rate in [8_000, 44_100, 48_000, 96_000] {
            for tail in <[Vec<f64>; 2]>::from(sides(recorded, rate)) {
                let energy: f64 = tail.iter().map(|v| v * v).sum();
                // Over the whole band the mean of its octaves by their width.
                let hz = |i: usize| (f64::from(rate) / 2.0) * (i as f64 + 0.5) / 4096.0;
                let of = |i| recorded.late(hz(i)).powi(2);
                let want = (0..4096).map(of).sum::<f64>() / 4096.0;
                let off = 10.0 * (energy / want).log10();
                assert!((-2.0..0.0).contains(&off), "{kind:?} at {rate}: {off} dB");
            }
        }
    }
}

#[test]
fn keeps_a_held_note_about_as_loud() {
    let sound = wave(3 * RATE as usize, 109, 0.3, &[]);
    let mut timeline = Timeline::new(RATE).unwrap();
    timeline.add(Part::audio(sound, RATE).unwrap()).unwrap();
    let dry = timeline.measure().unwrap().loudest;
    for kind in KINDS {
        let timeline = timeline.clone().room(Room::new(kind)).unwrap();
        let off = timeline.measure().unwrap().loudest - dry;
        assert!(off.abs() < 2.5, "{kind:?}: {off} dB");
    }
}

/// Where the time goes: run by hand with `--ignored --nocapture`.
#[test]
#[ignore = "times, for doc/dev/room.md"]
fn takes_how_long() {
    use std::time::Instant;
    let church = Room::new(RoomKind::Church);
    let timeline = piece();
    let start = Instant::now();
    let timeline = timeline.room(church).unwrap();
    println!("made in {:?}", start.elapsed());
    let mut mixer = timeline.mixer();
    mixer.seek(48_000);
    let mut block = [0.0; 128];
    let start = Instant::now();
    mixer.fill(&mut block);
    println!("after a seek {:?}", start.elapsed());
    let blocks = 1000;
    let mut room = Reverb::new(timeline.room.as_ref().unwrap(), 2);
    let mut out = vec![0.0; 2 * 1024];
    room.fill(1024 * 200, &mut out, |_, _, out| out.fill(0.1));
    let start = Instant::now();
    for i in 0..blocks {
        room.fill(1024 * (201 + i), &mut out, |_, _, out| out.fill(0.1));
    }
    println!("a block of 1024 {:?}", start.elapsed() / blocks as u32);
}
