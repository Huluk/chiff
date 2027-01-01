use super::*;
use chiff::arrange::{
    Bars, Chord, ChordKind, Figure, HandError, Harmony, Key, Mode, OrnamentStyle, RightFigure,
    fingerstyle, left_hand, ornaments, right_hand, track_chords,
};
use chiff::{
    Data, Direction, Flute, Guitar, Harp, Instrument, Join, OnBeat, Onset, Ornament, PalmMute,
    Part, Phone, Piano, PianoPedal, PlainTone, Session, Singer, Spread, Swell, Tuning, TuningTable,
    Voice, Vowel, play_ornaments,
};

fn read(json: &str) -> Track {
    parse_track(json).unwrap_or_else(|e| panic!("{json}: {e}"))
}

/// The track as [`improvise::expression`] returns it, only where asked.
#[test]
fn improvises_an_expression_where_asked() {
    let read = |expression: &str| {
        let json = format!(
            r#"{{"instrument": {{"piano": {{}}}}, "style": "melody", "seed": 3{expression}, "events": [
                    {{"note": {{"pitch": {{"key": 60}}, "start": 0, "length": 9}}}},
                    {{"note": {{"pitch": {{"key": 72}}, "start": 9, "length": 9, "gain_db": 2}}}}]}}"#
        );
        parse_track(&json).unwrap_or_else(|_| panic!("{json}"))
    };
    let written = read("");
    assert_eq!(read(r#", "expression": "as_written""#), written);
    let improvised = read(r#", "expression": "improvised""#);
    assert_ne!(improvised, written);
    assert_eq!(improvised, improvise::expression(written.clone(), 0.5));
    let chosen = |style: &str| read(&format!(r#", "expression": {{"improvised": {{{style}}}}}"#));
    assert_eq!(chosen(""), improvised);
    assert_eq!(
        chosen(r#""strength": 0.9"#),
        improvise::expression(written, 0.9)
    );
}

#[test]
fn refuses_an_expression_it_does_not_know() {
    for (expression, says) in [
        (r#""plain""#, "unknown variant `plain`"),
        (r#"{"improvised": {"much": 1}}"#, "unknown field `much`"),
        (r#"{"plain": {}}"#, "unknown variant `plain`"),
        ("0.5", "\"improvised\""),
    ] {
        let json = format!(
            r#"{{"instrument": {{"piano": {{}}}}, "style": "melody", "events": [], "expression": {expression}}}"#
        );
        let error = parse_track(&json).err().unwrap().to_string();
        assert!(error.contains(says), "{expression}: {error}");
    }
}

const C: &str = r#""key": {"tonic": 0, "mode": "major"}"#;

fn found(track: &Track, bars: &Bars) -> Harmony {
    let key = Key::new(0, Mode::Major);
    Harmony::new(key, track_chords(track, bars, key).unwrap())
}

/// The track as [`split_hands`] or [`chiff::arrange::left_hand`] returns it,
/// before its expression.
#[test]
fn finds_or_makes_up_a_left_hand_where_asked() {
    let read = |more: &str| {
        read(&format!(
            r#"{{"instrument": {{"piano": {{}}}}, "style": {{"harmony": {{"lead": "highest"}}}}{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 40}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 74}}, "start": 1000000, "length": 1000000}}}}]}}"#
        ))
    };
    let written = read("");
    assert_eq!(read(r#", "left_hand": "as_written""#), written);
    let split = split_hands(written.clone());
    assert_ne!(split, written);
    assert_eq!(read(r#", "left_hand": "split""#), split);
    assert_eq!(
        read(r#", "expression": "improvised", "left_hand": "split""#),
        improvise::expression(split, 0.5)
    );
    let bars = Bars::new(vec![Micros(0), Micros(2_000_000)], 3);
    let under = |bars: &Bars, figure| {
        left_hand(written.clone(), bars, figure, &found(&written, bars)).unwrap()
    };
    let improvised = |more: &str| {
        let bars = r#""bars": [0, 2000000], "beats": 3"#;
        read(&format!(
            r#", "left_hand": {{"improvised": {{{bars}, {C}{more}}}}}"#
        ))
    };
    assert_ne!(improvised(""), written);
    assert_eq!(improvised(""), under(&bars, Figure::Broken));
    let bars = bars.division(3);
    for (name, figure) in [
        ("broken", Figure::Broken),
        ("bass_and_chords", Figure::BassAndChords),
        ("held", Figure::Held),
        ("hymn", Figure::Hymn),
        ("moving_bass", Figure::MovingBass),
        ("open_fifths", Figure::OpenFifths),
        ("open_chords", Figure::OpenChords),
        ("rising", Figure::Rising),
        ("strong_and_weak", Figure::StrongAndWeak),
    ] {
        let read = improvised(&format!(r#", "division": 3, "figure": "{name}""#));
        assert_eq!(read, under(&bars, figure), "{name}");
    }
}

/// The track as [`chiff::arrange::fingerstyle`] returns it, with chords given or found.
#[test]
fn plays_a_guitar_fingerstyle() {
    let read = |more: &str| {
        read(&format!(
            r#"{{"instrument": {{"guitar": {{}}}}, "style": "melody"{more}, "events": [
                    {{"note": {{"pitch": {{"key": 64}}, "start": 0, "length": 2000000}}}}]}}"#
        ))
    };
    let written = read("");
    let bars = Bars::new(vec![Micros(0), Micros(2_000_000)], 4);
    let harmony = found(&written, &bars);
    let both = fingerstyle(written.clone(), &bars, &harmony).unwrap();
    assert!(both.events.len() > 1);
    assert_eq!(read(r#", "fingerstyle": "as_written""#), written);
    let improvised = |chords: &str| {
        let hand = format!(r#""bars": [0, 2000000], "beats": 4, {C}{chords}"#);
        read(&format!(r#", "fingerstyle": {{"improvised": {{{hand}}}}}"#))
    };
    assert_eq!(improvised(""), both);
    let f = Chord::new(5, ChordKind::Major);
    let harmony = Harmony::new(harmony.key, vec![(Micros(0), f)]);
    let under_f = fingerstyle(written, &bars, &harmony).unwrap();
    assert_ne!(under_f, both);
    assert_eq!(
        improvised(r#", "chords": [[0, {"root": 5, "kind": "major"}]]"#),
        under_f
    );
}

/// The track as [`chiff::arrange::right_hand`] returns it, before a left hand
/// and the expression.
#[test]
fn makes_a_right_hand_fuller_where_asked() {
    let read = |more: &str| {
        read(&format!(
            r#"{{"instrument": {{"piano": {{}}}}, "style": "melody"{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 76}}, "start": 1000000, "length": 1000000}}}}]}}"#
        ))
    };
    let written = read("");
    assert_eq!(read(r#", "right_hand": "as_written""#), written);
    let bars = Bars::new(vec![Micros(0), Micros(2_000_000)], 3);
    let harmony = found(&written, &bars);
    let improvised_in = |key: &str, more: &str, others: &str| {
        let bars = r#""bars": [0, 2000000], "beats": 3"#;
        read(&format!(
            r#", "right_hand": {{"improvised": {{{bars}, {key}{more}}}}}{others}"#
        ))
    };
    let improvised = |others: &str| improvised_in(C, "", others);
    let fuller = right_hand(
        written.clone(),
        &bars,
        RightFigure::Fuller { amount: 0.5 },
        &harmony,
    )
    .unwrap();
    assert_ne!(fuller, written);
    assert_eq!(improvised(""), fuller);
    let chord = Chord::new(9, ChordKind::Minor);
    let given = Harmony::new(Key::new(9, Mode::Dorian), vec![(Micros(0), chord)]);
    assert_eq!(
        improvised_in(
            r#""key": {"tonic": 9, "mode": "dorian"}"#,
            r#", "division": 3, "amount": 0.9, "chords": [[0, {"root": 9, "kind": "minor"}]]"#,
            ""
        ),
        right_hand(
            written.clone(),
            &bars.clone().division(3),
            RightFigure::Fuller { amount: 0.9 },
            &given
        )
        .unwrap()
    );
    // The left hand has the chords of the melody alone.
    let both = left_hand(fuller.clone(), &bars, Figure::Broken, &harmony).unwrap();
    assert_ne!(both, fuller);
    let left = |more: &str| {
        format!(
            r#", "left_hand": {{"improvised": {{"bars": [0, 2000000], "beats": 3, {C}{more}}}}}"#
        )
    };
    assert_eq!(improvised(&left("")), both);
    assert_eq!(
        improvised(&left(r#", "alone": true"#)).events,
        both.events[fuller.events.len()..]
    );
    assert_eq!(
        improvised(r#", "expression": "improvised""#),
        improvise::expression(fuller.clone(), 0.5)
    );
    // One line needs one hand, also with the notes added.
    assert_eq!(improvised(r#", "left_hand": "split""#), fuller);
}

/// The voices of a right hand, by name and as the instrument has them.
#[test]
fn adds_the_voice_asked_for() {
    let bars = Bars::new((0..5).map(|i| Micros(i * 2_000_000)).collect(), 4);
    let read = |instrument: &str, more: &str| {
        let notes = [67, 69, 71, 72, 71, 69, 67, 67].iter().zip(0..);
        let notes: Vec<String> = notes
            .map(|(key, i)| {
                format!(
                    r#"{{"note": {{"pitch": {{"key": {key}}}, "start": {}, "length": 1000000}}}}"#,
                    i * 1_000_000
                )
            })
            .collect();
        read(&format!(
            r#"{{"instrument": {{"{instrument}": {{}}}}, "style": "melody"{more}, "events": [{}]}}"#,
            notes.join(", ")
        ))
    };
    for instrument in ["organ", "harpsichord", "piano"] {
        let written = read(instrument, "");
        let harmony = found(&written, &bars);
        let improvised = |more: &str| {
            let hand =
                format!(r#""bars": [0, 2000000, 4000000, 6000000, 8000000], "beats": 4, {C}"#);
            read(
                instrument,
                &format!(r#", "right_hand": {{"improvised": {{{hand}{more}}}}}"#),
            )
        };
        let voice = |figure| right_hand(written.clone(), &bars, figure, &harmony).unwrap();
        for (name, figure) in [
            ("second_voice", RightFigure::SecondVoice),
            ("moving_voice", RightFigure::MovingVoice),
            ("suspensions", RightFigure::Suspensions),
            ("lute_style", RightFigure::LuteStyle),
        ] {
            let read = improvised(&format!(r#", "figure": "{name}""#));
            assert_ne!(read, written, "{name}");
            assert_eq!(read, voice(figure), "{instrument}, {name}");
        }
        let usual = match instrument {
            "piano" => right_hand(
                written.clone(),
                &bars,
                RightFigure::Fuller { amount: 0.5 },
                &harmony,
            )
            .unwrap(),
            "harpsichord" => voice(RightFigure::LuteStyle),
            _ => voice(RightFigure::SecondVoice),
        };
        assert_eq!(improvised(""), usual, "{instrument}");
    }
}

/// Chords struck unevenly, last of all.
#[test]
fn strikes_chords_unevenly_where_asked() {
    let read = |more: &str| {
        read(&format!(
            r#"{{"instrument": {{"piano": {{}}}}, "style": {{"harmony": {{"lead": "highest"}}}},
                    "seed": 4{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 1000000, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 64}}, "start": 1000000, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 60}}, "start": 1000000, "length": 1000000}}}}]}}"#
        ))
    };
    let written = read("");
    assert_eq!(read(r#", "unevenness": 0"#), written);
    let uneven = read(r#", "unevenness": 0.5"#);
    assert_ne!(uneven, written);
    assert_eq!(uneven, improvise::unevenness(written.clone(), 0.5));
    let trilled = r#", "expression": "improvised", "ornaments": {"given": [[0, "trill"]]}"#;
    let both = read(&format!(r#"{trilled}, "unevenness": 1"#));
    assert_eq!(both, improvise::unevenness(read(trilled), 1.0));
}

/// The ornaments given or made up, after the expression.
#[test]
fn plays_ornaments_where_asked() {
    let read = |more: &str| {
        read(&format!(
            r#"{{"instrument": {{"harp": {{"kind": "folk"}}}}, "style": "melody", "seed": 4,
                    "expression": "improvised"{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 72}}, "start": 1000000, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 74}}, "start": 2000000, "length": 1000000}}}}]}}"#
        ))
    };
    let written = read("");
    assert_eq!(read(r#", "ornaments": "as_written""#), written);
    for (name, ornament) in [
        ("trill", Ornament::Trill),
        ("closed_trill", Ornament::ClosedTrill),
        ("mordent", Ornament::Mordent),
        ("turn", Ornament::Turn),
        ("cut", Ornament::Cut),
        ("strike", Ornament::Strike),
        ("roll", Ornament::Roll),
        ("shake", Ornament::Shake),
        ("short_shake", Ornament::ShortShake),
        ("strike_up", Ornament::StrikeUp),
        ("lean_above", Ornament::LeanAbove),
        ("lean_below", Ornament::LeanBelow),
        ("port_de_voix", Ornament::PortDeVoix),
    ] {
        let given = read(&format!(r#", "ornaments": {{"given": [[2, "{name}"]]}}"#));
        assert_ne!(given, written);
        assert_eq!(
            given,
            play_ornaments(written.clone(), &[(2, ornament)], None)
        );
    }
    for (json, ornament) in [
        (r#"{"second_voice": 4}"#, Ornament::SecondVoice(4)),
        (
            r#"{"rolled_chord": [3, 7, 12]}"#,
            Ornament::RolledChord([3, 7, 12]),
        ),
        (
            r#"{"falling_chord": [3, 7, 0]}"#,
            Ornament::FallingChord([3, 7, 0]),
        ),
    ] {
        let given = read(&format!(r#", "ornaments": {{"given": [[2, {json}]]}}"#));
        assert_ne!(given, written);
        let ornaments = [(2, ornament)];
        assert_eq!(given, play_ornaments(written.clone(), &ornaments, None));
    }
    let bars = Bars::new(vec![Micros(0), Micros(3_000_000)], 1).division(3);
    let improvised = |more: &str| {
        let bars = r#""bars": [0, 3000000], "beats": 1, "division": 3"#;
        read(&format!(
            r#", "ornaments": {{"improvised": {{{bars}{more}}}}}"#
        ))
    };
    let played = |style, amount| {
        let ornaments = ornaments(&written, &bars, style, amount, None);
        play_ornaments(written.clone(), &ornaments, None)
    };
    assert_eq!(improvised(""), played(OrnamentStyle::Harp, 0.33));
    let folk = improvised(r#", "style": "folk""#);
    assert_eq!(folk, played(OrnamentStyle::Folk, 0.5));
    // Over chords given: F minor under the C and the D.
    let harmony = r#", "harmony": {"key": {"tonic": 5, "mode": "minor"},
                     "chords": [[0, {"root": 5, "kind": "minor"}]]}, "amount": 1"#;
    let given = vec![(Micros(0), Chord::new(5, ChordKind::Minor))];
    let given = Harmony::new(Key::new(5, Mode::Minor), given);
    let signs = ornaments(&written, &bars, OrnamentStyle::Harp, 1.0, Some(&given));
    assert_ne!(
        signs,
        ornaments(&written, &bars, OrnamentStyle::Harp, 1.0, None)
    );
    let over = play_ornaments(written.clone(), &signs, None);
    assert_eq!(improvised(harmony), over);
    for (name, style) in [
        ("harp", OrnamentStyle::Harp),
        ("folk", OrnamentStyle::Folk),
        ("galant", OrnamentStyle::Galant),
        ("harpsichord", OrnamentStyle::Harpsichord),
        ("classical", OrnamentStyle::Classical),
    ] {
        let read = improvised(&format!(r#", "style": "{name}", "amount": 1"#));
        assert_eq!(read, played(style, 1.0), "{name}");
    }
    assert_ne!(played(OrnamentStyle::Folk, 1.0), written);
    // In a scale given, here E flat minor's for the turn on D.
    let scale = Key::new(3, Mode::Minor).scale();
    let json = serde_json::to_string(&scale).unwrap();
    let turn = read(&format!(
        r#", "ornaments": {{"given": [[2, "turn"]], "scale": {json}}}"#
    ));
    let given = [(2, Ornament::Turn)];
    assert_eq!(turn, play_ornaments(written.clone(), &given, Some(scale)));
    assert_ne!(turn, play_ornaments(written.clone(), &given, None));
    let added = ornaments(&written, &bars, OrnamentStyle::Folk, 1.0, None);
    assert_eq!(
        read(&format!(
            r#", "ornaments": {{"scale": {json}, "improvised":
                    {{"bars": [0, 3000000], "beats": 1, "division": 3, "amount": 1,
                      "style": "folk"}}}}"#
        )),
        play_ornaments(written.clone(), &added, Some(scale))
    );
}

#[test]
fn refuses_ornaments_it_does_not_know() {
    for (ornaments, says) in [
        (r#""plain""#, "unknown variant `plain`"),
        ("{}", "need one of"),
        (r#"{"scale": null}"#, "need one of"),
        (
            r#"{"given": [], "improvised": {"bars": [0, 9], "beats": 1}}"#,
            "need one of",
        ),
        (r#"{"given": [], "scale": [true]}"#, "length 12"),
        (r#"{"given": [], "key": 1}"#, "unknown field `key`"),
    ] {
        let json = format!(
            r#"{{"instrument": {{"piano": {{}}}}, "style": "melody", "events": [], "ornaments": {ornaments}}}"#
        );
        let error = parse_track(&json).err().unwrap().to_string();
        assert!(error.contains(says), "{ornaments}: {error}");
    }
}

#[test]
fn plays_the_usual_figure_of_an_instrument() {
    let read = |figure: &str| {
        read(&format!(
            r#"{{"instrument": {{"organ": {{}}}}, "style": "melody",
                    "left_hand": {{"improvised": {{"bars": [0, 9], "beats": 4, {C}{figure}}}}},
                    "events": [{{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 9}}}}]}}"#
        ))
    };
    let usual = read("");
    assert_eq!(usual, read(r#", "figure": "hymn""#));
    assert_ne!(usual, read(r#", "figure": "broken""#));
}

/// The track of the doc's example has both hands and an expression.
#[test]
fn reads_the_track_of_the_json_doc() {
    let doc = include_str!("../../../../../doc/dev/json.md");
    let (_, tracks) = doc.split_once("\n## Sessions and tracks\n").unwrap();
    let (_, json) = tracks.split_once("```json\n").unwrap();
    let track = read(json.split_once("```").unwrap().0);
    let is_lower = |event: &&Event| matches!(event, Event::Note(n) if n.hand == Hand::Lower);
    assert!(track.events.iter().filter(is_lower).count() > 3);
    assert_eq!(track.events.iter().filter(|e| !is_lower(e)).count(), 3);
    assert_eq!(track.style, Style::Harmony(Lead::Highest));
    Part::track(&Session::new(48_000).unwrap(), &track).unwrap();
}

/// The left hand without the melody, for a track of its own; silence
/// without a chord.
#[test]
fn plays_a_left_hand_alone() {
    let read = |more: &str| {
        read(&format!(
            r#"{{"instrument": {{"harp": {{}}}}, "style": "melody", "expression": "improvised",
                    "left_hand": {{"improvised": {{"bars": [0, 2000000], "beats": 4, {C}{more}}}}},
                    "events": [{{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 2000000}}}}]}}"#
        ))
    };
    let both = read(r#", "alone": false"#);
    assert_eq!(both, read(""));
    let alone = read(r#", "alone": true"#);
    assert!(!alone.events.is_empty());
    assert_eq!(alone.events, both.events[1..]);
    let none = read(r#", "alone": true, "chords": []"#);
    assert_eq!(none.events, []);
    for track in [alone, none] {
        Part::track(&Session::new(48_000).unwrap(), &track).unwrap();
    }
}

#[test]
fn refuses_a_hand_that_cannot_be_written() {
    let refused = |instrument: &str, hand: &str, bars: &str| {
        let json = format!(
            r#"{{"instrument": {{"{instrument}": {{}}}}, "style": "melody", "events": [],
                    "{hand}": {{"improvised": {{"bars": {bars}, "beats": 4, {C}}}}}}}"#
        );
        match parse_track(&json) {
            Err(ReadError::Hand(failure)) => (failure.hand, failure.error),
            other => panic!("{json}: {other:?}"),
        }
    };
    for hand in ["left_hand", "right_hand"] {
        let flute = refused("flute", hand, "[0, 9]");
        assert_eq!(flute, (hand, HandError::Instrument));
        assert_eq!(refused("piano", hand, "[]"), (hand, HandError::Bars));
        let guitar = refused("guitar", hand, "[0, 9]");
        assert_eq!(guitar, (hand, HandError::Instrument));
    }
    let hand = "fingerstyle";
    let piano = refused("piano", hand, "[0, 9]");
    assert_eq!(piano, (hand, HandError::Instrument));
    assert_eq!(refused("guitar", hand, "[]"), (hand, HandError::Bars));
}

#[test]
fn reads_every_field_of_a_track_and_the_builders_defaults() {
    let c4 = |start, length| {
        Event::Note(TrackNote::new(
            Pitch::Key(60),
            Micros(start),
            Micros(length),
        ))
    };
    let cases = [
        (
            r#"{"instrument": {"harp": {}}, "style": "strums", "events": [
                    {"note": {"pitch": {"key": 60}, "start": 0, "length": 500000}}]}"#,
            Track::new(
                Instrument::Harp(Harp::default()),
                Style::Strums,
                vec![c4(0, 500_000)],
            ),
        ),
        (
            r#"{"instrument": {"flute": {}}, "style": "melody", "seed": 18446744073709551615,
                    "variation": "per_sound", "gain_db": -6.5, "tempo_factor": 0.5,
                    "sections": [0, 2000000], "fade_out_at": -1,
                    "note_end": "fade", "pedal": [[5, 100], [90, 0]], "events": [
                    {"note": {"pitch": {"exact": {"key": 69, "cents": -13.7}}, "start": 7,
                    "length": 8, "gain_db": 1.5, "weight": 0.25, "emphasis": -0.5, "palm_mute": 7, "swell": 30,
                    "join": {"onset": {"tongued": {"attack_fraction": 0.45}}}}}]}"#,
            Track::new(
                Instrument::Flute(Flute::default()),
                Style::Melody,
                vec![Event::Note(
                    TrackNote::new(
                        Pitch::Exact {
                            key: 69,
                            cents: -13.7,
                        },
                        Micros(7),
                        Micros(8),
                    )
                    .gain_db(1.5)
                    .weight(0.25)
                    .emphasis(-0.5)
                    .palm_mute(PalmMute::percent(7))
                    .swell(Swell::percent(30))
                    .join(Join::Onset(Onset::Tongued {
                        attack_fraction: 0.45,
                    })),
                )],
            )
            .seed(u64::MAX)
            .variation(Variation::PerSound)
            .gain_db(-6.5)
            .tempo_factor(0.5)
            .sections(vec![Micros(0), Micros(2_000_000)])
            .fade_out_at(Micros(-1))
            .note_end(NoteEnd::Fade)
            .pedal(vec![
                (Micros(5), PianoPedal::DOWN),
                (Micros(90), PianoPedal::UP),
            ]),
        ),
        (
            r#"{"instrument": {"guitar": {"kind": "classical"}}, "style": "single", "events": [
                    {"chord": {"pitches": [{"key": 52}, {"key": 59}], "start": 0, "length": 9,
                    "gain_db": -3, "weight": 1, "accent": {"index": 1, "boost_db": 2.5},
                    "direction": "falling", "spread": {"offsets": [0, 4000]},
                    "on_beat": "last", "emphasis": [0.5, -1], "palm_mute": 50, "swell": 101}}]}"#,
            Track::new(
                Instrument::Guitar(Guitar::default().kind(chiff::GuitarKind::Classical)),
                Style::Single,
                vec![Event::Chord(
                    TrackChord::new(vec![Pitch::Key(52), Pitch::Key(59)], Micros(0), Micros(9))
                        .gain_db(-3.0)
                        .weight(1.0)
                        .accent(Accent::new(1, 2.5))
                        .direction(Direction::Falling)
                        .spread(Spread::Offsets(vec![Micros(0), Micros(4_000)]))
                        .on_beat(OnBeat::Last)
                        .emphasis(vec![0.5, -1.0])
                        .palm_mute(PalmMute::USUAL),
                )],
            ),
        ),
        (
            r#"{"instrument": {"piano": {}}, "style": {"harmony": {"lead": "highest"}},
                    "events": [{"chord": {"pitches": [], "start": 0, "length": 1}},
                    {"note": {"pitch": {"key": 48}, "start": 0, "length": 1, "hand": "lower"}},
                    {"note": {"pitch": {"key": 72}, "start": 0, "length": 1, "hand": "upper"}}]}"#,
            Track::new(
                Instrument::Piano(Piano::default()),
                Style::Harmony(Lead::Highest),
                vec![
                    Event::Chord(TrackChord::new(vec![], Micros(0), Micros(1))),
                    Event::Note(
                        TrackNote::new(Pitch::Key(48), Micros(0), Micros(1)).hand(Hand::Lower),
                    ),
                    Event::Note(TrackNote::new(Pitch::Key(72), Micros(0), Micros(1))),
                ],
            ),
        ),
        (
            r#"{"instrument": {"voice": {"singer": {"base": "male"}}}, "style": "melody",
                    "events": [
                    {"note": {"pitch": {"key": 60}, "start": 0, "length": 1,
                    "phone": {"vowel": "o"}}},
                    {"note": {"pitch": {"key": 60}, "start": 1, "length": 1, "phone": "hum"}},
                    {"note": {"pitch": {"key": 60}, "start": 2, "length": 1, "phone": null}}]}"#,
            Track::new(
                Instrument::Voice(Voice::new(Singer::male())),
                Style::Melody,
                vec![
                    Event::Note(
                        TrackNote::new(Pitch::Key(60), Micros(0), Micros(1)).phone(Vowel::O),
                    ),
                    Event::Note(
                        TrackNote::new(Pitch::Key(60), Micros(1), Micros(1)).phone(Phone::Hum),
                    ),
                    c4(2, 1),
                ],
            ),
        ),
        (
            r#"{"instrument": {"claves": {}}, "style": "hits", "events": [
                    {"hit": {"start": 0, "strength": "accented", "gain_db": -3}},
                    {"hit": {"start": 500000}}]}"#,
            Track::new(
                Instrument::Claves(chiff::Claves::default()),
                Style::Hits,
                vec![
                    Event::Hit(
                        TrackHit::new(Micros(0))
                            .strength(chiff::Strength::Accented)
                            .gain_db(-3.0),
                    ),
                    Event::Hit(TrackHit::new(Micros(500_000))),
                ],
            ),
        ),
        (
            r#"{"instrument": {"plain_tone": {}}, "style": {"harmony": {"lead": "none"}},
                    "events": []}"#,
            Track::new(
                Instrument::PlainTone(PlainTone::default()),
                Style::Harmony(Lead::None),
                vec![],
            ),
        ),
        (
            r#"{"instrument": {"plain_tone": {}}, "style": {"harmony": {"lead": "equal"}},
                    "events": []}"#,
            Track::new(
                Instrument::PlainTone(PlainTone::default()),
                Style::Harmony(Lead::Equal),
                vec![],
            ),
        ),
        (
            r#"{"instrument": {"plain_tone": {}}, "style": {"harmony": {"lead": {"given":
                    [[0, {"key": 72}], [500000, {"exact": {"key": 74, "cents": 0.5}}]]}}},
                    "events": []}"#,
            Track::new(
                Instrument::PlainTone(PlainTone::default()),
                Style::Harmony(Lead::Given(vec![
                    (Micros(0), Pitch::Key(72)),
                    (
                        Micros(500_000),
                        Pitch::Exact {
                            key: 74,
                            cents: 0.5,
                        },
                    ),
                ])),
                vec![],
            ),
        ),
    ];
    for (json, track) in cases {
        assert_eq!(read(json), track, "{json}");
    }
}

#[test]
fn refuses_a_track_not_of_its_shape_and_a_key_outside_0_to_127() {
    let track = |event: &str| {
        format!(
            r#"{{"instrument": {{"harp": {{}}}}, "style": "strums", "events": [{{}}, {event}]}}"#
        )
        .replace(
            "{}, ",
            r#"{"note": {"pitch": {"key": 60}, "start": 0, "length": 1}}, "#,
        )
    };
    let cases = [
            (r#"{"instrument": {"harp": {}}, "style": "strums"}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "arpeggio", "events": []}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "strums", "events": [], "tempo": 1}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "strums", "events": [], "note_end": null}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "strums", "events": [], "expression": "plain"}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": "improvised"}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": {"improvised": {"bars": [0, 1]}}}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": {"improvised": {"bars": [0, 1], "beats": 256}}}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": {"improvised": {"bars": [0, 1], "beats": 4}}}"#.to_owned(), None),
            (r#"{"instrument": {"piano": {}}, "style": "melody", "events": [], "right_hand": "improvised"}"#.to_owned(), None),
            (r#"{"instrument": {"piano": {}}, "style": "melody", "events": [], "right_hand": {"improvised": {"bars": [0, 1], "beats": 4, "figure": "held"}}}"#.to_owned(), None),
            (track(r#"{"hit": {"start": 0, "length": 1}}"#), None),
            (track(r#"{"hit": {"start": 0, "strength": null}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 60}, "start": 0}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 1.5}, "start": 0, "length": 1}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 60}, "start": 0, "length": 1, "hand": "left"}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 128}, "start": 0, "length": 1}}"#), Some((128, Some(1)))),
            (track(r#"{"chord": {"pitches": [{"key": 60}, {"exact": {"key": -1, "cents": 0}}], "start": 0, "length": 1}}"#), Some((-1, Some(1)))),
            (r#"{"instrument": {"harp": {}}, "style": {"harmony": {"lead": {"given": [[0, {"key": 300}]]}}}, "events": []}"#.to_owned(), Some((300, None))),
        ];
    for (json, key) in cases {
        match (parse_track(&json), key) {
            (Err(ReadError::Json(_)), None) => {}
            (Err(ReadError::Key { key, at }), Some(expected)) => {
                assert_eq!((key, at), expected, "{json}")
            }
            (other, _) => panic!("{json}: {:?}", other.map(|_| ())),
        }
    }
}

#[test]
fn reads_a_session_and_its_tuning() {
    let scl = "! x.scl\nx\n 2\n 700.0\n 2/1\n";
    let cases = [
        (
            r#"{"sample_rate": 48000}"#.to_owned(),
            Session::new(48_000).unwrap(),
        ),
        (
            r#"{"sample_rate": 24000, "a4_hz": 415.3, "tuning": {"table": "equal"}}"#.to_owned(),
            Session::new(24_000).unwrap().a4(415.3),
        ),
        (
            r#"{"sample_rate": 44100, "tuning": {"table": {"twelve":
                    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -11.5]}}}"#
                .to_owned(),
            Session::new(44_100)
                .unwrap()
                .tuning(Tuning::Table(TuningTable::twelve([
                    0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, -11.5,
                ]))),
        ),
        (
            format!(
                r#"{{"sample_rate": 8000, "tuning": {{"table": {{"scala": {{"scl": {scl:?}}}}}}}}}"#
            ),
            Session::new(8_000)
                .unwrap()
                .tuning(Tuning::Table(TuningTable::scala(scl, None).unwrap())),
        ),
    ];
    for (json, expected) in cases {
        match session(&json, Data::default()) {
            Ok(got) => assert_eq!(got, expected, "{json}"),
            Err(_) => panic!("{json}"),
        }
    }
    assert!(matches!(
        session(r#"{"sample_rate": 48000, "a4": 440}"#, Data::default()),
        Err(SessionError::Json(_))
    ));
}
