//! Renders a short piece on a timeline and writes it to a 48 kHz,
//! 32-bit float WAV, for listening: mono and dry, or in stereo and in a room
//! where asked for.
//!
//! cargo run --release -p chiff --example piece -- OUT.wav [BPM [stereo] [small|hall|church]]
//!
//! Four bars at 96 beats a minute unless given: a flute's melody over a
//! guitar's strums, the claves on two and four, and a shaker made here, to
//! show a sound from elsewhere.

use chiff::{
    Claves, Event, Flute, Guitar, Instrument, Micros, Part, Pitch, Room, RoomKind, Session, Stereo,
    Strength, Style, Timeline, Track, TrackChord, TrackHit, TrackNote,
};

const RATE: u32 = 48_000;

const MELODY: [(u8, f64, f64); 13] = [
    (76, 0.0, 1.0),
    (79, 1.0, 1.0),
    (76, 2.0, 0.5),
    (74, 2.5, 0.5),
    (72, 3.0, 1.0),
    (77, 4.0, 1.5),
    (76, 5.5, 0.5),
    (74, 6.0, 2.0),
    (74, 8.0, 0.5),
    (76, 8.5, 0.5),
    (77, 9.0, 1.0),
    (79, 10.0, 2.0),
    (72, 12.0, 4.0),
];

const CHORDS: [[u8; 5]; 4] = [
    [48, 52, 55, 60, 64],
    [53, 57, 60, 65, 69],
    [43, 50, 55, 59, 65],
    [48, 52, 55, 60, 64],
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .ok_or("usage: piece OUT.wav [BPM [stereo] [small|hall|church]]")?;
    let bpm: f64 = args.next().map_or(Ok(96.0), |bpm| bpm.parse())?;
    let (mut stereo, mut room) = (false, None);
    for how in args {
        match how.as_str() {
            "stereo" => stereo = true,
            "small" => room = Some(Room::new(RoomKind::Small)),
            "hall" => room = Some(Room::new(RoomKind::Hall)),
            "church" => room = Some(Room::new(RoomKind::Church)),
            _ => return Err(format!("{how} is neither stereo nor a room").into()),
        }
    }
    // Tempo is the caller's: beats become times here.
    let beat = |beats: f64| Micros::from_secs_f64(beats * 60.0 / bpm);

    let mut melody = Vec::new();
    for (key, start, length) in MELODY {
        let (start, end) = (beat(start)?, beat(start + length)?);
        let length = Micros(end.0 - start.0);
        melody.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
    }
    let mut strums = Vec::new();
    let mut hits = Vec::new();
    for (bar, chord) in CHORDS.iter().enumerate() {
        for half in [0.0, 2.0] {
            let start = beat(bar as f64 * 4.0 + half)?;
            let pitches = chord.iter().map(|key| Pitch::Key(*key)).collect();
            strums.push(Event::Chord(TrackChord::new(pitches, start, beat(2.0)?)));
            let hit = TrackHit::new(beat(bar as f64 * 4.0 + half + 1.0)?);
            hits.push(Event::Hit(match half {
                0.0 => hit,
                _ => hit.strength(Strength::Accented),
            }));
        }
    }
    let tracks = [
        Track::new(Instrument::Flute(Flute::default()), Style::Melody, melody),
        Track::new(Instrument::Guitar(Guitar::default()), Style::Strums, strums).gain_db(-4.0),
        Track::new(Instrument::Claves(Claves::default()), Style::Hits, hits),
    ];

    let session = Session::new(RATE)?;
    let mut timeline = Timeline::new(RATE)?.room(room)?;
    if stereo {
        timeline = timeline.stereo(Stereo::default())?;
    }
    for (track, pan) in tracks.iter().zip([-0.4, 0.4, 0.8]) {
        timeline.add(Part::track(&session, track)?.pan(pan))?;
    }
    let shaker = Part::audio(shaker(), RATE)?.pan(-0.8);
    for eighth in 0..32 {
        let part = shaker.clone().at(beat(f64::from(eighth) / 2.0)?);
        let gain_db = if eighth % 2 == 0 { -32.0 } else { -26.0 };
        timeline.add(part.gain_db(gain_db))?;
    }
    while timeline.render_next(0)? {}

    let spec = hound::WavSpec {
        channels: timeline.channels() as u16,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut wav = hound::WavWriter::create(&out, spec)?;
    let mut mixer = timeline.mixer();
    let mut block = [0.0; 1024];
    loop {
        let count = mixer.fill(&mut block);
        if count == 0 {
            break;
        }
        for sample in &block[..count] {
            wav.write_sample(*sample)?;
        }
    }
    wav.finalize()?;
    let seconds = timeline.samples() as f64 / f64::from(RATE);
    eprintln!("{out}: {seconds:.2} s");
    Ok(())
}

/// 60 ms of noise, dying away.
fn shaker() -> Vec<f32> {
    let mut state = 1u32;
    let mut last = 0.0;
    (0..RATE * 60 / 1000)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = f64::from(state) / f64::from(u32::MAX) * 2.0 - 1.0;
            let high = noise - last;
            last = noise;
            let t = f64::from(i) / f64::from(RATE);
            (high * 0.5 * (t / 0.01).min(1.0) * (-t / 0.012).exp()) as f32
        })
        .collect()
}
