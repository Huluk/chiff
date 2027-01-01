//! Files made byte by byte, read and played.

use chiff::{
    Capability, Error as Refused, Event, Flute, Guitar, Harp, Instrument, InstrumentKind, Lead,
    Micros, Organ, Part, Piano, PianoPedal, Pitch, PlainTone, Session, Singer, Strength, Style,
    Timeline, TrackNote, Voice,
};
use chiff_midi::{Error, MidiFile, read};

/// A file of `format` with `division` and `tracks`, each its events without
/// the end.
fn file(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"MThd\0\0\0\x06".to_vec();
    for field in [format, tracks.len() as u16, division] {
        bytes.extend(field.to_be_bytes());
    }
    for track in tracks {
        bytes.extend(b"MTrk");
        bytes.extend((track.len() as u32 + 4).to_be_bytes());
        bytes.extend(*track);
        bytes.extend([0, 0xff, 0x2f, 0]);
    }
    bytes
}

/// One track at 100 ticks to a quarter, at first 5 ms each.
fn one(events: &[u8]) -> MidiFile {
    read(&file(0, 100, &[events])).unwrap()
}

/// Key, start and length in ms of each note of part `i`.
fn notes(file: &MidiFile, i: usize) -> Vec<(u8, i64, i64)> {
    let ms = |time: Micros| time.0 / 1000;
    let part = &file.parts[i];
    part.notes
        .iter()
        .map(|n| (n.key, ms(n.start), ms(n.length)))
        .collect()
}

#[test]
fn reads_notes_let_go_either_way_under_a_running_status() {
    let file = one(&[
        0, 0x90, 60, 80, 100, 60, 0, 0, 62, 80, 50, 0x80, 62, 64, 0, 0xa0, 62, 1, 0, 0xd0, 3, 0,
        0x90, 64, 1, 100, 64, 0,
    ]);
    assert_eq!(
        notes(&file, 0),
        [(60, 0, 500), (62, 500, 250), (64, 750, 500)]
    );
    assert_eq!(file.parts[0].notes[2].velocity, 1);
}

#[test]
fn pairs_notes_of_one_key_in_the_order_they_are_struck() {
    let file = one(&[
        0, 0x90, 60, 80, 20, 60, 80, 20, 60, 0, 20, 60, 0, 0, 62, 80, 0, 62, 0, 0, 65, 80, 40, 65,
        // Never let go.
        80,
    ]);
    assert_eq!(
        notes(&file, 0),
        [
            (60, 0, 200),
            (60, 100, 200),
            (62, 300, 0),
            (65, 300, 200),
            (65, 500, 0)
        ]
    );
    // All notes off.
    let file = one(&[
        0, 0x90, 60, 80, 0, 0x91, 60, 80, 20, 0xb0, 123, 0, 20, 0x81, 60, 0,
    ]);
    assert_eq!(notes(&file, 0), [(60, 0, 100)]);
    assert_eq!(notes(&file, 1), [(60, 0, 200)]);
}

/// The tempo is of all tracks, whichever it stands in, and does not drift.
#[test]
fn follows_the_tempo() {
    let tempo = [
        0, 0xff, 0x51, 3, 0x0f, 0x42, 0x40, 100, 0xff, 0x51, 3, 0, 0, 7,
    ];
    let song = [50, 0x90, 60, 80, 100, 60, 0];
    let played = read(&file(1, 100, &[&tempo, &song])).unwrap();
    assert_eq!(notes(&played, 0), [(60, 500, 500)]);
    // 50 ticks of 0.07 µs after the first second.
    assert_eq!(played.parts[0].notes[0].length, Micros(500_004));
    // Thirds of a quarter of 500 ms: 3000 of them are 500 s to the µs.
    let mut thirds = Vec::new();
    for _ in 0..3000 {
        thirds.extend([0, 0x90, 60, 80, 1, 60, 0]);
    }
    let played = read(&file(0, 3, &[&thirds])).unwrap();
    let last = played.parts[0].notes[2999];
    assert_eq!(last.start.0 + last.length.0, 500_000_000);
}

#[test]
fn reads_ticks_of_film_frames() {
    let song = [100, 0x90, 60, 80, 100, 60, 0];
    // 25 frames of 40 ticks: a tick is 1 ms, whatever the tempo.
    let tempo = [0, 0xff, 0x51, 3, 0, 0, 7];
    let played = read(&file(1, 0xe728, &[&tempo, &song])).unwrap();
    assert_eq!(notes(&played, 0), [(60, 100, 100)]);
    assert!(played.bars.is_empty());
    // 29.97 frames of 100 ticks: 100 ticks are a frame.
    let played = read(&file(0, 0xe364, &[&song])).unwrap();
    assert_eq!(played.parts[0].notes[0].start, Micros(33_367));
}

#[test]
fn tells_parts_by_track_channel_and_program() {
    let upper = [
        0, 0xff, 3, 5, b'O', b'b', b'e', b'r', 0xe4, 0, 0xc0, 73, 0, 0x90, 72, 80, 10, 72, 0, 0,
        0xc0, 46, 0, 0x90, 74, 80, 10, 74, 0, 0, 0x99, 75, 80, 0, 34, 80, 0, 36, 80, 10, 75, 0, 0,
        34, 0, 0, 36, 0,
    ];
    // The channel's program is set in the other track.
    let lower = [0, 0x90, 48, 80, 10, 48, 0];
    let file = read(&file(1, 100, &[&upper, &lower])).unwrap();
    let parts: Vec<_> = file
        .parts
        .iter()
        .map(|p| (p.track, p.channel, p.program, p.percussion))
        .collect();
    assert_eq!(
        parts,
        [
            (0, 0, 73, None),
            (0, 0, 46, None),
            (0, 9, 0, Some(75)),
            (0, 9, 0, Some(34)),
            (0, 9, 0, Some(36)),
            (1, 0, 73, None),
        ]
    );
    assert_eq!(file.parts[0].name.as_deref(), Some("Oberä"));
    assert_eq!(file.parts[5].name, None);
    let kinds: Vec<_> = file
        .parts
        .iter()
        .map(|p| p.instrument().map(|i| i.kind()))
        .collect();
    use InstrumentKind::{Claves, Flute, Harp, Metronome};
    assert_eq!(
        kinds,
        [
            Some(Flute),
            Some(Harp),
            Some(Claves),
            Some(Metronome),
            None,
            Some(Flute)
        ]
    );
    let bell = file.parts[3].track(file.parts[3].instrument().unwrap());
    assert_eq!(bell.style, Style::Hits);
    let [Event::Hit(hit)] = &bell.events[..] else {
        panic!("{:?}", bell.events)
    };
    assert_eq!((hit.strength, hit.gain_db), (Strength::Accented, 0.0));
}

#[test]
fn holds_the_pedal() {
    let file = one(&[
        0, 0x90, 60, 80, 0, 0xb0, 64, 64, 10, 64, 127, 10, 64, 63, 10, 64, 100, 0, 64, 0, 10, 64,
        90, 10, 0x90, 60, 0,
    ]);
    // To the nearest 10 %, and left down, it is so to the end.
    let pedal = [(0, 50), (50, 100), (100, 50), (150, 0), (200, 70), (250, 0)];
    let pedal = pedal.map(|(at, depth)| (Micros::from_millis(at), PianoPedal::percent(depth)));
    assert_eq!(file.parts[0].pedal, pedal);
    let piano = Instrument::Piano(Piano::default());
    assert_eq!(file.parts[0].track(piano).pedal, pedal);
}

#[test]
fn bends_a_note_where_it_starts() {
    let song = [
        0, 0xe0, 0, 0x60, 0, 0x90, 60, 80, 10, 60, 0, // Half the range up.
        0, 0xb0, 101, 0, 0, 100, 0, 0, 6, 12, 0, 38, 50, 0, 0x90, 61, 80, 10, 61, 0,
        // Of a parameter not registered.
        0, 0xb0, 99, 1, 0, 6, 1, 0, 0x90, 62, 80, 10, 62, 0, // All reset.
        0, 0xb0, 121, 0, 0, 0x90, 63, 80, 10, 63, 0,
    ];
    let file = one(&song);
    let cents: Vec<f64> = file.parts[0].notes.iter().map(|n| n.cents).collect();
    assert_eq!(cents, [100.0, 625.0, 625.0, 0.0]);
    let track = file.parts[0].track(Instrument::Harp(Harp::default()));
    let pitches: Vec<Pitch> = track
        .events
        .iter()
        .map(|e| match e {
            Event::Note(note) => note.pitch,
            other => panic!("{other:?}"),
        })
        .collect();
    let cents = 100.0;
    assert_eq!(pitches[0], Pitch::Exact { key: 60, cents });
    assert_eq!(pitches[3], Pitch::Key(63));
}

fn played(file: &MidiFile, instrument: Instrument) -> Vec<TrackNote> {
    let note = |event| match event {
        Event::Note(note) => note,
        other => panic!("{other:?}"),
    };
    let track = file.parts[0].track(instrument);
    track.events.into_iter().map(note).collect()
}

#[test]
fn plays_as_loud_as_struck() {
    let file = one(&[
        0, 0x90, 60, 80, 0, 61, 40, 0, 62, 127, 1, 0xb0, 7, 50, 0, 11, 0, 1, 0x90, 63, 80, 1, 63, 0,
    ]);
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.01, "{a} {b}");
    let piano = played(&file, Instrument::Piano(Piano::default()));
    near(piano[0].gain_db, 0.0);
    near(piano[1].gain_db, -12.04);
    near(piano[2].gain_db, 8.03);
    near(piano[3].gain_db, -132.04);
    let emphasis = |notes: &[TrackNote]| -> Vec<f64> { notes.iter().map(|n| n.emphasis).collect() };
    assert_eq!(emphasis(&piano), [0.0, -1.0, 1.0, 0.0]);
    let harp = played(&file, Instrument::Harp(Harp::default()));
    assert_eq!(emphasis(&harp), [0.0, -1.0, 1.0, 0.0]);
    let flute = played(&file, Instrument::Flute(Flute::default()));
    near(flute[1].gain_db, -12.04);
    assert_eq!(emphasis(&flute), [0.0, -1.0, 1.0, 0.0]);
    let plain = played(&file, Instrument::PlainTone(PlainTone::default()));
    near(plain[1].gain_db, -12.04);
    assert_eq!(emphasis(&plain), [0.0; 4]);
    let organ = played(&file, Instrument::Organ(Organ::default()));
    assert_eq!(organ[1].gain_db, 0.0);
    near(organ[3].gain_db, -132.04);
}

#[test]
fn counts_bars() {
    let ms =
        |times: &[i64]| -> Vec<Micros> { times.iter().map(|&t| Micros::from_millis(t)).collect() };
    // A note of 500 ticks: into the second bar of 4/4.
    let long = [0, 0x90, 60, 80, 0x83, 0x74, 60, 0];
    assert_eq!(one(&long).bars, ms(&[0, 2000, 4000]));
    // 6/8 for one bar, then 3/4.
    let mut song = vec![0, 0xff, 0x58, 4, 6, 3, 36, 8];
    song.extend([0, 0x90, 60, 80, 0x82, 0x2c, 0xff, 0x58, 4, 3, 2, 24, 8]);
    song.extend([0x81, 0x48, 0x90, 60, 0]);
    let file = one(&song);
    assert_eq!(file.bars, ms(&[0, 1500, 3000]));
    let metres: Vec<_> = file
        .metres
        .iter()
        .map(|(at, m)| (at.0, m.beats, m.unit))
        .collect();
    assert_eq!(metres, [(0, 6, 8), (1_500_000, 3, 4)]);
    assert_eq!(one(&[]).bars, []);
    // A day of one-tick bars at a tick to a quarter is not counted.
    let bars = [
        0, 0xff, 0x58, 4, 1, 6, 1, 8, 0, 0x90, 60, 80, 0x84, 0x80, 0, 60, 0,
    ];
    assert_eq!(read(&self::file(0, 1, &[&bars])).unwrap().bars, []);
}

#[test]
fn refuses_what_is_no_file() {
    let good = file(0, 100, &[&[0, 0x90, 60, 80, 100, 60, 0]]);
    assert!(read(&good).is_ok());
    for length in 0..good.len() {
        let cut = read(&good[..length]);
        match length {
            0..4 => assert_eq!(cut, Err(Error::NotMidi)),
            // The header alone, and a chunk's head cut off as padding.
            14..22 => assert_eq!(cut.map(|f| f.parts), Ok(vec![])),
            _ => assert_eq!(cut, Err(Error::CutShort), "{length}"),
        }
    }
    assert_eq!(read(&file(2, 100, &[])), Err(Error::Format(2)));
    let malformed = |bytes: &[u8]| match read(bytes) {
        Err(Error::Malformed { what, at }) => (what, at),
        other => panic!("{other:?}"),
    };
    assert_eq!(malformed(&file(0, 0, &[])), ("no length of a tick", 12));
    assert_eq!(malformed(&file(0, 0x8001, &[])).1, 12);
    let track = |events: &[u8]| malformed(&file(0, 100, &[events]));
    assert_eq!(track(&[0, 60, 80]), ("data of no message", 23));
    assert_eq!(
        track(&[0, 0x90, 0x90]),
        ("a message cut off by the next", 24)
    );
    assert_eq!(track(&[0, 0xf8]), ("a message only sent live", 23));
    let number = "a number of more than 4 bytes";
    assert_eq!(track(&[0x80, 0x80, 0x80, 0x80, 0]), (number, 22));
    // Two days in one step at a tick to a quarter.
    let days = [0, 0x90, 60, 80, 0x95, 0xc6, 0, 60, 0];
    assert_eq!(read(&file(0, 1, &[&days])), Err(Error::TooLong));
}

/// Bytes at random and good files with bytes changed: refused or read, and
/// never a panic, an endless loop or a list of any length.
#[test]
fn survives_anything() {
    let song = [
        0, 0xff, 0x58, 4, 6, 3, 36, 8, 0, 0xff, 0x51, 3, 7, 0, 0, 0, 0xc0, 24, 0, 0xb0, 64, 127, 5,
        0x90, 60, 80, 10, 64, 80, 20, 60, 0, 1, 0xe0, 0, 80, 30, 0x90, 64, 0, 0, 0xb0, 64, 0,
    ];
    let good = file(1, 96, &[&song, &song]);
    let mut state = 1u64;
    let mut random = |below: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize % below
    };
    let mut fine = 0;
    for _ in 0..20_000 {
        let mut bytes = good.clone();
        for _ in 0..1 + random(4) {
            let at = random(bytes.len());
            bytes[at] = random(256) as u8;
        }
        if let Ok(file) = read(&bytes) {
            fine += 1;
            assert!(file.bars.len() <= 1 << 16);
            assert!(file.bars.is_sorted());
            for part in file.parts {
                let _ = part.track(Instrument::Harp(Harp::default()));
                assert!(part.notes.iter().all(|n| n.start.0 >= 0 && n.length.0 >= 0));
                assert!(part.notes.is_sorted_by_key(|n| n.start));
            }
        }
    }
    assert!(fine > 1000, "{fine}");
}

/// Every program chiff has plays, with chords, a note of no length and one of
/// two minutes.
#[test]
fn plans_with_every_instrument() {
    let session = Session::new(8_000).unwrap().with_data(chiff_organ::data());
    let mut had = 0;
    for program in 0..128 {
        let song = [
            0, 0xc0, program, 0, 0x90, 74, 80, 0, 78, 70, 0, 81, 60, 50, 74, 0, 0, 74, 90, 0, 74,
            0, 0, 78, 0, 0x81, 0xbb, 0x40, 81, 0,
        ];
        let file = one(&song);
        let part = &file.parts[0];
        let Some(instrument) = part.instrument() else {
            continue;
        };
        had += 1;
        assert!(instrument.supports(Capability::Harmony));
        let track = part.track(instrument);
        assert_eq!(track.style, Style::Harmony(Lead::Equal));
        assert_eq!(part.notes[2].length, Micros(120_250_000));
        let mut timeline = Timeline::new(8_000).unwrap();
        timeline
            .add(Part::track(&session, &track).unwrap())
            .unwrap();
        assert_eq!(timeline.held() / 8_000, 60);
    }
    assert_eq!(had, 10);
    // One the file does not name.
    let line = one(&[0, 0x90, 60, 80, 100, 60, 0, 0, 62, 80, 100, 62, 0]);
    for instrument in [
        Instrument::Guitar(Guitar::default()),
        Instrument::Flute(Flute::default()),
        Instrument::Voice(Voice::new(Singer::female())),
    ] {
        Part::track(&session, &line.parts[0].track(instrument)).unwrap();
    }
    let chord = one(&[0, 0x90, 60, 80, 0, 64, 80, 100, 60, 0, 0, 64, 0]);
    let singer = Instrument::Voice(Voice::new(Singer::female()));
    let refused = Part::track(&session, &chord.parts[0].track(singer));
    assert_eq!(refused.unwrap_err(), Refused::InvalidEvent { at: 1 });
}
