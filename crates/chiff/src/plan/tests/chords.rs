//! Chords, and the notes of a harmony.

use super::*;

/// 30 ms written is 45802 µs at this factor.
#[test]
fn chords_harmony_notes_within_the_spread_as_timed() {
    let chorded = |start: i64| {
        let next = TrackNote::new(Pitch::Key(74), Micros(start), ms(100));
        let events = vec![note(72, 0, 100), Event::Note(next)];
        let track = Track::new(piano(), Style::Harmony(Lead::Highest), events)
            .tempo_factor(f64::from_bits(0x3fe4_f5c3_5c7d_52f9));
        let plan = session().plan(&track).unwrap();
        plan.placements()[0].level < 1.0
    };
    assert_eq!((chorded(45_802), chorded(45_803)), (true, false));
}

/// The strings of a chord struck at once are plucked not quite alike by another
/// seed, the highest in time; seed 0 and other instruments play as written.
#[test]
fn plucks_a_harps_chord_in_a_harmony_by_seed() {
    let starts = |instrument: Instrument, seed| {
        let events = vec![Event::Chord(chord(&[48, 55, 60, 64], 0, 1000))];
        let track = Track::new(instrument, Style::Harmony(Lead::Highest), events)
            .seed(seed)
            .note_end(NoteEnd::Fade);
        let plan = at_once().plan(&track).unwrap();
        let placed = plan.placements().iter();
        placed.map(|p| (p.at, p.gain)).collect::<Vec<_>>()
    };
    let harp = || Instrument::Harp(Harp::default());
    let plain = starts(harp(), 0);
    assert!(plain.iter().all(|p| p.0 == plain[0].0));
    for seed in 1..20 {
        let played = starts(harp(), seed);
        assert_eq!(played, starts(harp(), seed));
        assert_ne!(played, starts(harp(), seed + 1));
        assert_eq!(played.len(), 4);
        // At most 6 ms late, the first of them in time.
        let first = played.iter().map(|p| p.0).min();
        assert_eq!(first, Some(plain[0].0));
        assert!(played.iter().all(|p| p.0 - plain[0].0 <= 289), "{played:?}");
        assert_eq!(starts(piano(), seed), starts(piano(), 0));
    }
}

#[test]
fn plays_chords_as_their_instrument_does() {
    let accented = chord(&[60, 64, 67, 72], 0, 1000).accent(Accent::new(0, 6.0));
    let plan = at_once()
        .plan(
            &Track::new(piano(), Style::Single, vec![Event::Chord(accented.clone())])
                .note_end(NoteEnd::Fade),
        )
        .unwrap();
    let [clip] = plan.clips() else {
        panic!("one clip")
    };
    assert_eq!(
        clip.id().as_str(),
        format!(
            "k1-piano-r7-48000-c-{}_{}_{}_{}-a0_{:016x}-up-nat-s0",
            bits(60),
            bits(64),
            bits(67),
            bits(72),
            6.0f64.to_bits()
        )
    );
    let clarinet = || Instrument::Clarinet(Clarinet::default());
    let plan = at_once()
        .plan(&Track::new(
            clarinet(),
            Style::Single,
            vec![Event::Chord(accented.clone())],
        ))
        .unwrap();
    assert_eq!(plan.clips().len(), 4);
    let gains: Vec<_> = plan.placements().iter().map(|p| p.gain).collect();
    assert_eq!(gains, [from_db(6.0), 1.0, 1.0, 1.0]);
    let spread = chord(&[60, 64], 100, 1000).spread(Spread::Offsets(vec![ms(300), ms(0)]));
    let plan = at_once()
        .plan(&Track::new(
            clarinet(),
            Style::Single,
            vec![Event::Chord(spread)],
        ))
        .unwrap();
    let placed: Vec<_> = plan
        .placements()
        .iter()
        .map(|p| (plan.clips()[p.clip].id().as_str().to_owned(), p.at, p.count))
        .collect();
    assert_eq!(
        placed,
        [
            (
                format!("k1-clarinet-r7-48000-n-{}-s0", bits(64)),
                4_800,
                50_880
            ),
            (
                format!("k1-clarinet-r7-48000-n-{}-s0", bits(60)),
                19_200,
                36_480
            ),
        ]
    );
    let plan = at_once()
        .plan(
            &Track::new(
                guitar(),
                Style::Single,
                vec![Event::Chord(accented.direction(Direction::Falling))],
            )
            .note_end(NoteEnd::Fade),
        )
        .unwrap();
    let [clip] = plan.clips() else {
        panic!("one clip")
    };
    assert_eq!(
        clip.id().as_str(),
        format!(
            "k1-guitar_flat_top-r9-48000-c-{}_{}_{}_{}-a0_{:016x}-down-nat-s0",
            bits(60),
            bits(64),
            bits(67),
            bits(72),
            6.0f64.to_bits()
        )
    );
    for instrument in [piano(), guitar(), clarinet()] {
        let empty = |spread| {
            let chord = chord(&[], 0, 100).spread(spread);
            Track::new(instrument.clone(), Style::Single, vec![Event::Chord(chord)])
        };
        let plan = at_once().plan(&empty(Spread::Natural)).unwrap();
        assert_eq!(
            (plan.clips().len(), plan.placements().len(), plan.samples()),
            (0, 0, 0)
        );
        assert_eq!(
            at_once().plan(&empty(Spread::Offsets(vec![]))),
            Err(Error::InvalidSpread { at: Some(0) })
        );
    }
}

#[test]
fn plans_a_harmony_chord_as_its_notes() {
    let harmony = |events| {
        let track = Track::new(piano(), Style::Harmony(Lead::Highest), events);
        session()
            .plan(&track.variation(Variation::PerSound))
            .unwrap()
    };
    assert_eq!(
        harmony(vec![
            Event::Chord(chord(&[60, 64, 67], 100, 500)),
            note(72, 600, 400)
        ]),
        harmony(vec![
            note(60, 100, 500),
            note(64, 100, 500),
            note(67, 100, 500),
            note(72, 600, 400)
        ]),
    );
}
