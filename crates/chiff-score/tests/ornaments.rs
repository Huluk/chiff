//! The ornaments chiff adds to a left hand made up here.

use chiff::improvise::{Bars, OrnamentStyle, ornaments};
use chiff::{
    Event, Harpsichord, Instrument, Micros, Organ, Ornament, Pitch, Style, Track, TrackNote,
};
use chiff_score::{Figure, Harmony};

fn left_hand(track: Track, bars: &Bars, figure: Figure) -> Track {
    chiff_score::left_hand(track, bars, figure, &Harmony::default())
}

/// Notes of `keys` and lengths in eighths of `eighth` µs.
fn melody(instrument: Instrument, eighth: i64, notes: &[(u8, i64)]) -> Track {
    let mut at = 0;
    let mut events = Vec::new();
    for &(key, eighths) in notes {
        let (start, length) = (Micros(at * eighth), Micros(eighths * eighth));
        events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
        at += eighths;
    }
    Track::new(instrument, Style::Melody, events)
}

/// The first half of The Irish Washerwoman, in G, without its upbeat.
fn jig() -> Vec<(u8, i64)> {
    [
        71, 67, 67, 62, 67, 67, 71, 67, 71, 74, 72, 71, 72, 69, 69, 64, 69, 69, 72, 69, 72, 76, 74,
        72, 71, 67, 67, 62, 67, 67, 71, 67, 71, 74, 72, 71, 72, 71, 72, 69, 74, 72,
    ]
    .into_iter()
    .map(|key| (key, 1))
    .chain([(71, 1), (67, 1), (67, 1), (67, 3)])
    .collect()
}

fn overlap(one: &TrackNote, other: &TrackNote) -> bool {
    let ends = |note: &TrackNote| note.start.0 + note.length.0;
    one.start.0 < ends(other) && other.start.0 < ends(one)
}

/// A left hand with a line of its own gets some, chords and a folk style
/// none, and the melody keeps those it has alone.
#[test]
fn ornaments_a_line_of_the_left_hand() {
    let tune = [
        (67, 2),
        (72, 2),
        (74, 3),
        (72, 1),
        (71, 2),
        (67, 2),
        (69, 2),
        (74, 2),
        (76, 4),
        (74, 2),
        (72, 2),
        (71, 3),
        (69, 1),
        (67, 4),
        (72, 8),
    ];
    let square = Bars::new((0..=5).map(|i| Micros(i * 2_400_000)).collect(), 4);
    let compound = Bars::new((0..=8).map(|i| Micros(i * 1_800_000)).collect(), 2).division(3);
    for instrument in [
        Instrument::Harpsichord(Harpsichord::default()),
        Instrument::Organ(Organ::default()),
    ] {
        for (tune, bars) in [(&tune[..], &square), (&jig(), &compound)] {
            let alone = melody(instrument.clone(), 300_000, tune);
            for figure in [
                Figure::Broken,
                Figure::BassAndChords,
                Figure::Held,
                Figure::Hymn,
                Figure::OpenFifths,
            ] {
                let both = left_hand(alone.clone(), bars, figure);
                assert!(both.events.len() > tune.len());
                for seed in 0..50 {
                    let both = both.clone().seed(seed);
                    let chosen = ornaments(&both, bars, OrnamentStyle::Classical, 1.0);
                    assert!(chosen.iter().all(|(at, _)| *at < tune.len()), "{figure:?}");
                }
            }
            let both = left_hand(alone.clone(), bars, Figure::MovingBass);
            let (mut upper, mut lower) = (0, 0);
            for seed in 0..50 {
                let (alone, both) = (alone.clone().seed(seed), both.clone().seed(seed));
                let classical = OrnamentStyle::Classical;
                let chosen = ornaments(&both, bars, classical, 1.0);
                let (high, low): (Vec<_>, Vec<_>) =
                    chosen.iter().partition(|(at, _)| *at < tune.len());
                assert_eq!(high, ornaments(&alone, bars, classical, 1.0));
                let note = |at: usize| match &both.events[at] {
                    Event::Note(note) => note,
                    other => panic!("{other:?}"),
                };
                for (at, _) in &low {
                    assert!(high.iter().all(|(on, _)| !overlap(note(*at), note(*on))));
                }
                let sounds =
                    |pair: &[(usize, Ornament)]| note(pair[0].0).start <= note(pair[1].0).start;
                assert!(chosen.windows(2).all(sounds));
                upper += high.len();
                lower += low.len();
                let folk = ornaments(&both, bars, OrnamentStyle::Folk, 1.0);
                assert!(folk.iter().all(|(at, _)| *at < tune.len()));
            }
            assert!(0 < lower && lower < upper, "{lower} {upper}");
        }
    }
}
