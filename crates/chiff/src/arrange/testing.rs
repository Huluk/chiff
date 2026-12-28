//! Melodies and bars for the tests.

use crate::{Event, Instrument, Micros, Piano, Pitch, Style, Track, TrackNote};

use crate::arrange::bars::Bars;
use crate::arrange::{Harmony, Key, track_chords, track_key};

pub(crate) fn on(instrument: Instrument, mut track: Track) -> Track {
    track.instrument = instrument;
    track
}

/// `track` some semitones higher.
pub(crate) fn up(mut track: Track, semitones: u8) -> Track {
    for event in &mut track.events {
        if let Event::Note(TrackNote {
            pitch: Pitch::Key(key),
            ..
        }) = event
        {
            *key += semitones;
        }
    }
    track
}

/// Notes of `keys` (0: a rest) and lengths in beats of 500 ms.
pub(crate) fn melody(notes: &[(u8, i64)]) -> Track {
    let mut at = 0;
    let mut events = Vec::new();
    for &(key, beats) in notes {
        if key > 0 {
            let (start, length) = (Micros(at * 500_000), Micros(beats * 500_000));
            events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
        }
        at += beats;
    }
    let piano = Instrument::Piano(Piano::default());
    Track::new(piano, Style::Melody, events)
}

/// `count` bars of `beats` beats of 500 ms.
pub(crate) fn bars(count: i64, beats: u8) -> Bars {
    let length = 500_000 * i64::from(beats);
    Bars::new((0..=count).map(|i| Micros(i * length)).collect(), beats)
}

/// The first two lines of Twinkle, Twinkle, Little Star, in C.
pub(crate) fn twinkle() -> Track {
    melody(&[
        (72, 1),
        (72, 1),
        (79, 1),
        (79, 1),
        (81, 1),
        (81, 1),
        (79, 2),
        (77, 1),
        (77, 1),
        (76, 1),
        (76, 1),
        (74, 1),
        (74, 1),
        (72, 2),
    ])
}

/// The chords found for `track` in `key`.
pub(crate) fn in_key(track: &Track, bars: &Bars, key: Key) -> Harmony {
    Harmony::new(key, track_chords(track, bars, key).unwrap())
}

/// The harmony found for `track`, whose key is not known.
pub(crate) fn of_guessed_key(track: &Track, bars: &Bars) -> Harmony {
    in_key(track, bars, track_key(track, bars).unwrap().unwrap())
}
