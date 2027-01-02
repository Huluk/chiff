//! Slurs asked for in tracks: the guitar's hammer-ons and pull-offs, and those of
//! the winds, the cello and the voice.

use super::*;
use crate::plan::legato::Step;
use crate::{Ornament, Part, Timeline, play_ornaments};

fn slurred(key: u8, start: i64, length: i64) -> Event {
    Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(length)).join(Join::Slur))
}

fn melody(events: Vec<Event>) -> Track {
    Track::new(guitar(), Style::Melody, events)
}

fn sound(track: &Track) -> Vec<f32> {
    let mut timeline = Timeline::new(48_000).unwrap();
    let part = Part::track(&session(), track).unwrap();
    timeline.add(part).unwrap();
    while timeline.render_next(0).unwrap() {}
    let mut sound = vec![0.0; timeline.samples() as usize];
    timeline.mixer().fill(&mut sound);
    sound
}

/// The level in dB of `sound` from `from` to `to` ms.
fn level(sound: &[f32], from: usize, to: usize) -> f64 {
    let part = &sound[48 * from..48 * to];
    let power: f64 = part.iter().map(|&x| f64::from(x).powi(2)).sum();
    10.0 * (power / part.len() as f64).log10()
}

/// The Hz of the notes of each clip, those slurred together in one.
fn strings(track: &Track) -> Vec<Vec<f64>> {
    let plan = session().plan(track).unwrap();
    let notes = plan.placements().iter().filter(|p| !p.release);
    let hz = |step: &Step| match step {
        Step::Note(note) => note.hz,
        Step::Rest(_) => panic!("a rest"),
    };
    notes
        .map(|p| {
            let clip = &plan.clips()[p.clip];
            match (clip.sound(), clip.as_legato()) {
                (Some(Sound::Note(note)), _) => vec![note.hz],
                (_, Some(string)) => string.steps.iter().map(hz).collect(),
                _ => panic!("no note"),
            }
        })
        .collect()
}

fn hz(key: u8) -> f64 {
    crate::plan::tuning::key_hz(key, 0.0, 440.0)
}

#[test]
fn a_slurred_note_sounds_on_from_the_pluck() {
    let slur = sound(&melody(vec![note(64, 0, 400), slurred(66, 400, 600)]));
    let alone = sound(&melody(vec![note(64, 0, 1000)]));
    // The very note up to the slur, heard as the finger lands.
    let off = |i: usize| f64::from((slur[i] - alone[i]).abs());
    let differs = (0..19_100).map(off).fold(0.0, f64::max);
    assert!(differs < 1e-6, "{differs}");
    // Then softer than a pluck, but heard.
    let plucked = sound(&melody(vec![note(64, 0, 400), note(66, 400, 600)]));
    let under = level(&plucked, 420, 600) - level(&slur, 420, 600);
    assert!((3.0..14.0).contains(&under), "{under}");
}

/// Under the palm too, it is struck as strongly as open and that very note; the
/// note slurred to it is under the same palm.
#[test]
fn a_muted_string_is_slurred_at_the_level_of_its_first_note() {
    let muted = |length| {
        let note = TrackNote::new(Pitch::Key(45), ms(0), ms(length));
        Event::Note(note.palm_mute(crate::PalmMute::USUAL))
    };
    let events = vec![muted(300), slurred(47, 300, 300)];
    let slur = sound(&melody(events.clone()));
    let harmony = Track::new(guitar(), Style::Harmony(Lead::Highest), events);
    assert_eq!(slur, sound(&harmony));
    let open = sound(&melody(vec![note(45, 0, 300), slurred(47, 300, 300)]));
    assert!(level(&slur, 320, 420) < level(&open, 320, 420) - 3.0);
    let alone = sound(&melody(vec![muted(600)]));
    let off = |i: usize| f64::from((slur[i] - alone[i]).abs());
    let differs = (0..14_300).map(off).fold(0.0, f64::max);
    assert!(differs < 1e-6, "{differs}");
}

#[test]
fn a_harmony_slurs_as_a_melody_does() {
    let events = vec![
        note(64, 0, 300),
        slurred(66, 300, 300),
        slurred(64, 600, 600),
        note(71, 1200, 300),
    ];
    let expected = vec![vec![hz(64), hz(66), hz(64)], vec![hz(71)]];
    assert_eq!(strings(&melody(events.clone())), expected);
    let harmony = |events| Track::new(guitar(), Style::Harmony(Lead::Highest), events);
    assert_eq!(strings(&harmony(events.clone())), expected);
    assert_eq!(
        sound(&melody(events.clone())),
        sound(&harmony(events.clone()))
    );
    // Over a bass that ends with it, to the nearest in pitch.
    let mut over = events;
    over.push(note(40, 0, 300));
    let mut found = strings(&harmony(over));
    found.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(found[0], [hz(40)]);
    assert_eq!(found[1], expected[0]);
}

#[test]
fn refuses_a_slur_with_nothing_before_it() {
    let refused = |events: Vec<Event>, style| {
        let plan = session().plan(&Track::new(guitar(), style, events));
        let slur = Error::Unsupported {
            instrument: InstrumentKind::Guitar,
            what: Capability::Slur,
        };
        assert_eq!(plan.unwrap_err(), slur);
    };
    for style in [Style::Melody, Style::Harmony(Lead::Equal)] {
        refused(vec![slurred(64, 0, 300)], style.clone());
        let after = |event| vec![note(64, 0, 300), event];
        refused(after(slurred(64, 300, 300)), style.clone());
        refused(after(slurred(66, 330, 300)), style.clone());
        // Times rounded, or a finger a little late, are no rest.
        let track = Track::new(guitar(), style, after(slurred(66, 310, 300)));
        assert_eq!(strings(&track), [[hz(64), hz(66)]]);
    }
    refused(vec![slurred(64, 0, 300)], Style::Single);
    refused(vec![note(62, 0, 300), slurred(64, 300, 300)], Style::Strums);
    let long = melody(vec![
        note(60, 0, 100),
        note(64, 100, 40_000),
        slurred(65, 40_100, 40_000),
    ]);
    let error = Error::InvalidLength {
        length: ms(80_000),
        at: Some(1),
    };
    assert_eq!(session().plan(&long).unwrap_err(), error);
}

#[test]
fn a_string_stops_with_its_last_note() {
    let events = || vec![note(64, 0, 300), slurred(65, 300, 300)];
    let released = sound(&melody(events()));
    let faded = sound(&melody(events()).note_end(NoteEnd::Fade));
    // Its body rings out over 400 ms.
    assert!((48 * 1000..48 * 1020).contains(&released.len()));
    assert!(faded.len() <= 48 * 610, "{}", faded.len());
    for sound in [&released, &faded] {
        assert!(sound.last().unwrap().abs() < 1e-3);
    }
    let cut = sound(&melody(events()).fade_out_at(ms(200)));
    assert!(cut.len() <= 48 * 2210);
    let plan = session().plan(&melody(events())).unwrap();
    let held = plan.held() - plan.lead_in();
    assert!(held.abs_diff(48 * 600) <= 2, "{held}");
}

#[test]
fn each_note_keeps_its_own_gain_and_emphasis() {
    let track = |gain: f64, emphasis: f64| {
        let next = TrackNote::new(Pitch::Key(66), ms(300), ms(500));
        let next = next.join(Join::Slur).gain_db(gain).emphasis(emphasis);
        sound(&melody(vec![note(64, 0, 300), Event::Note(next)]))
    };
    let plain = track(0.0, 0.0);
    let louder = level(&track(6.0, 0.0), 330, 700) - level(&plain, 330, 700);
    assert!((louder - 6.0).abs() < 0.1, "{louder}");
    assert_ne!(track(0.0, 1.0), plain);
    assert_eq!(track(0.0, 1.0)[..48 * 290], plain[..48 * 290]);
}

/// The level once rose before the pitch changed, and the note before swelled into an
/// extra beat: a trill stumbled.
#[test]
fn the_note_before_a_louder_slur_does_not_swell() {
    for attack in [crate::GuitarAttack::Finger, crate::GuitarAttack::Pick] {
        let trill = |gain: f64| {
            let last = TrackNote::new(Pitch::Key(63), ms(140), ms(300)).join(Join::Slur);
            let guitar = Instrument::Guitar(crate::Guitar::default().attack(attack));
            let events = vec![
                note(63, 0, 70),
                slurred(64, 70, 70),
                Event::Note(last.gain_db(gain)),
            ];
            sound(&Track::new(guitar, Style::Melody, events))
        };
        let (loud, even) = (trill(10.0), trill(0.0));
        // Where the loud one parts from the even one, the string has gone over.
        let raised = level(&loud, 170, 400) - level(&even, 170, 400);
        assert!((raised - 10.0).abs() < 0.1, "{raised}");
        let after = level(&loud, 170, 200);
        for from in (130..170).step_by(2) {
            let swell = level(&loud, from, from + 5) - after;
            assert!(swell < 2.0, "{attack:?} at {from} ms: {swell}");
        }
    }
}

#[test]
fn ornaments_are_slurred_but_the_tune_is_not_lost() {
    let ornamented = |ornament, length| {
        let track = melody(vec![note(64, 0, length), note(67, length, length)]);
        play_ornaments(track, &[(0, ornament)], None)
    };
    let counts = |ornament, length| -> Vec<usize> {
        let strings = strings(&ornamented(ornament, length));
        strings.iter().map(Vec::len).collect()
    };
    assert_eq!(counts(Ornament::Cut, 500), [2, 1]);
    assert_eq!(counts(Ornament::Mordent, 500), [3, 1]);
    // The note held after a trill is plucked anew.
    assert_eq!(counts(Ornament::Trill, 500), [3, 1, 1]);
    // Each short note of a roll is plucked, the note after it slurred.
    assert_eq!(counts(Ornament::Roll, 900), [1, 2, 2, 1]);
    // A run into the next note goes over several strings.
    let run = Ornament::Run { notes: 3, parts: 4 };
    assert_eq!(counts(run, 1000), [1, 1, 1, 1, 1]);

    let plain = sound(&melody(vec![note(64, 0, 500), note(67, 500, 500)]));
    for ornament in [
        Ornament::Cut,
        Ornament::Strike,
        Ornament::Trill,
        Ornament::Mordent,
    ] {
        let played = sound(&ornamented(ornament, 500));
        let lost = level(&plain, 20, 480) - level(&played, 20, 480);
        assert!(lost < 6.0, "{ornament:?}: {lost}");
    }
}

/// The tune once dropped out by 10 dB where a short trill ended on a pull-off.
#[test]
fn the_note_an_ornament_ends_on_is_about_as_loud_as_plucked() {
    let held = |key: u8, ornament, plucked: bool| {
        let track = melody(vec![note(key, 0, 300), note(key + 5, 300, 300)]);
        let mut track = play_ornaments(track, &[(0, ornament)], None);
        let mut starts = 0;
        for event in &mut track.events {
            let Event::Note(note) = event else { continue };
            if note.pitch == Pitch::Key(key) {
                starts = starts.max(note.start.0 / 1000);
            }
            if plucked && note.join == Join::Slur {
                // As the ornament was before it was slurred.
                note.join = Join::Auto;
                note.gain_db = 0.0;
            }
        }
        level(&sound(&track), starts as usize + 20, 290)
    };
    for key in [57, 64, 71] {
        for ornament in [
            Ornament::Cut,
            Ornament::Strike,
            Ornament::Mordent,
            Ornament::ShortShake,
        ] {
            let lost = held(key, ornament, true) - held(key, ornament, false);
            assert!((-5.5..4.0).contains(&lost), "{ornament:?} on {key}: {lost}");
        }
    }
}

/// The instruments that slur by themselves too, and a voice.
fn sustained() -> [Instrument; 4] {
    [
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
        Instrument::Cello(crate::Cello::default()),
        Instrument::Voice(Voice::new(Singer::female())),
    ]
}

/// Long notes are slurred where asked, also where they do not quite meet.
#[test]
fn slurs_long_notes_where_asked() {
    for instrument in sustained() {
        let sung = instrument.kind() == InstrumentKind::Voice;
        let track = |events| Track::new(instrument.clone(), Style::Melody, events);
        let first = [note(60, 0, 500), note(60, 0, 485)];
        let [slur, parted] = first.map(|first| {
            let events = vec![first, slurred(62, 500, 500), slurred(64, 1000, 500)];
            track(events)
        });
        assert_eq!(mixed(&slur).1, mixed(&parted).1, "{instrument:?}");
        let by_rule = vec![note(60, 0, 500), note(62, 500, 500), note(64, 1000, 500)];
        let by_rule = mixed(&track(by_rule)).1;
        // A voice glides to every new pitch.
        assert_eq!(mixed(&slur).1 == by_rule, sung, "{instrument:?}");
        // The breath of a wind goes on: read from its entry, not from its attack.
        if matches!(instrument, Instrument::Flute(_) | Instrument::Clarinet(_)) {
            let plan = session().plan(&slur).unwrap();
            let entered = |p: &Placement| matches!(p.skip, Skip::RisingFrom { .. });
            let entered: Vec<_> = plan.placements().iter().map(entered).collect();
            assert_eq!(entered, [false, true, true], "{instrument:?}");
        }
    }
}

#[test]
fn refuses_a_slur_onto_no_other_pitch() {
    for instrument in sustained() {
        let refused = |events| {
            let track = Track::new(instrument.clone(), Style::Melody, events);
            let slur = Error::Unsupported {
                instrument: instrument.kind(),
                what: Capability::Slur,
            };
            assert_eq!(session().plan(&track).unwrap_err(), slur);
        };
        refused(vec![slurred(60, 0, 300)]);
        refused(vec![note(60, 0, 300), slurred(60, 300, 300)]);
        refused(vec![note(60, 0, 300), slurred(62, 316, 300)]);
    }
}

/// An ornament that starts on the pitch before starts anew, and does not refuse
/// the track.
#[test]
fn an_ornament_on_a_slurred_note_is_played() {
    for instrument in sustained().into_iter().chain([guitar()]) {
        let events = vec![note(60, 0, 600), slurred(62, 600, 600)];
        let track = Track::new(instrument.clone(), Style::Melody, events);
        for ornament in [Ornament::LeanBelow, Ornament::Mordent, Ornament::Trill] {
            let track = play_ornaments(track.clone(), &[(1, ornament)], None);
            assert!(track.events.len() > 2, "{ornament:?}");
            let plan = session().plan(&track);
            assert!(plan.is_ok(), "{instrument:?} {ornament:?}: {plan:?}");
        }
    }
}

/// The middle note of a short trill, hammered on, was hardly heard, and the trill stumbled.
#[test]
fn the_middle_note_of_a_short_trill_is_heard() {
    for key in [52, 59, 63, 71] {
        let track = melody(vec![note(key, 0, 300), note(key + 5, 300, 300)]);
        let mut trill = play_ornaments(track, &[(0, Ornament::Trill)], None);
        let slurred = level(&sound(&trill), 90, 145);
        for event in &mut trill.events {
            let Event::Note(note) = event else { continue };
            if note.join == Join::Slur {
                note.join = Join::Auto;
                note.gain_db = 0.0;
            }
        }
        let lost = level(&sound(&trill), 90, 145) - slurred;
        assert!((-3.0..1.5).contains(&lost), "{key}: {lost}");
    }
}
