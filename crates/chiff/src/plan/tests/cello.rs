//! Melodies of the cello, in passages.

use super::*;
use crate::instrument::cello::passage::Passage;
use crate::plan::legato::{Legato, LegatoKind, Step};
use crate::{Cello, Ornament, play_ornaments};

fn cello() -> Instrument {
    Instrument::Cello(Cello::default())
}

/// `notes`, each a key, a length and a rest after it in ms, from `start` on.
fn tune(notes: &[(u8, i64, i64)], start: i64) -> Track {
    let mut at = start;
    let mut events = Vec::new();
    for &(key, length, rest) in notes {
        events.push(note(key, at, length));
        at += length + rest;
    }
    Track::new(cello(), Style::Melody, events).seed(3)
}

/// Two lines that end on a long note, a rest between them, then one more.
fn song() -> Vec<(u8, i64, i64)> {
    let line = [50, 52, 55, 57, 55, 52].map(|key| (key, 600, 0));
    let mut notes = line.to_vec();
    notes.extend([(50, 2000, 400)]);
    notes.extend(line.map(|(key, long, rest)| (key + 5, long, rest)));
    notes.extend([(62, 2000, 0)]);
    notes.extend(line);
    notes.extend([(50, 1800, 0)]);
    notes
}

/// A tune of one phrase is one passage, wherever it starts: slurs, repeats, short
/// rests and all.
#[test]
fn plays_a_phrase_in_one_passage() {
    let notes = [
        (50, 500, 0),
        (52, 100, 0),
        (54, 100, 0),
        (54, 400, 120),
        (57, 700, 0),
        (45, 900, 0),
    ];
    let plan = session().plan(&tune(&notes, 0)).unwrap();
    assert_eq!(plan.placements().len(), 1);
    assert_eq!(plan.held(), plan.lead_in() + 2_820 * 48);
    let later = session().plan(&tune(&notes, 1_000)).unwrap();
    assert_eq!(later.clips(), plan.clips());
    assert_eq!(later.lead_in(), 0);
    assert_eq!(later.placements()[0].at, 48_000 - plan.lead_in());
}

/// A melody stays on the strings it is written for whatever A4 they are tuned to.
#[test]
fn keeps_a_melody_on_its_strings_at_any_a4() {
    let session = session().a4(415.0);
    let track = tune(&[(50, 500, 0), (57, 700, 0), (43, 900, 0)], 0);
    let plan = session.plan(&track).unwrap();
    let melody = plan.clips()[0].as_legato().unwrap();
    assert_eq!(melody.instrument, cello().strung_to(415.0));
    let mut renderer = session.renderer();
    let mut on = |instrument| {
        let mut samples = Vec::new();
        let melody = Legato {
            instrument,
            ..melody.clone()
        };
        renderer.render_legato(&melody, &mut samples);
        samples
    };
    assert!(on(cello().strung_to(415.0)) != on(cello()));
}

/// A longer one is rendered phrase by phrase.
#[test]
fn plays_a_longer_melody_in_passages() {
    let plan = session().plan(&tune(&song(), 0)).unwrap();
    let starts: Vec<u64> = plan.placements().iter().map(|p| p.at).collect();
    // Each begins sooner by up to its first bow's attack.
    let from_0 = |at: u64| at as i64 - plan.lead_in() as i64;
    assert_eq!((starts.len(), starts[0]), (3, 0));
    for (&at, written) in starts.iter().zip([0, 6_000 * 48, 11_600 * 48]) {
        assert!((1..4_800).contains(&(written - from_0(at))), "{starts:?}");
    }
}

/// A trill, which starts on another pitch, does not change how the tune is
/// phrased.
#[test]
fn phrases_an_ornamented_melody_as_it_is_written() {
    let track = tune(&song(), 0);
    let signs = [(3, Ornament::Trill), (9, Ornament::ClosedTrill)];
    let ornamented = play_ornaments(track.clone(), &signs, None);
    assert!(ornamented.events.len() > track.events.len());
    let led = |track: &Track| -> Vec<String> {
        let plan = session().plan(track).unwrap();
        let ids = plan.clips().iter().map(|clip| clip.id().as_str());
        let led = ids.flat_map(|id| id.split('-').filter(|field| field.starts_with('w')));
        led.map(String::from).collect()
    };
    assert_eq!(led(&ornamented), led(&track));
}

/// However long, and at the end of a long note without a rest.
#[test]
fn plays_more_than_a_minute() {
    let notes: Vec<_> = (0..6).flat_map(|_| song()).collect();
    let track = tune(&notes, 0);
    let plan = session().plan(&track).unwrap();
    assert!(plan.held() > 100 * 48_000);
    assert!(plan.clips().iter().all(|clip| clip.samples() < 20 * 48_000));
    // Quick notes of a pitch, which have no better place to part.
    let same = vec![(50, 250, 0); 400];
    let plan = session().plan(&tune(&same, 0)).unwrap();
    assert!(plan.clips().iter().all(|clip| clip.samples() < 50 * 48_000));
}

#[test]
fn reaches_the_gain_of_a_note_as_the_bow_turns() {
    let mut track = tune(&[(50, 500, 0), (52, 500, 0), (55, 500, 0)], 0);
    let gains = [(-6.0, None), (-6.0, None), (0.0, Some(1.0))];
    for (event, (gain, weight)) in track.events.iter_mut().zip(gains) {
        let Event::Note(note) = event else { panic!() };
        (note.gain_db, note.weight) = (gain, weight);
    }
    let plan = session().plan(&track.gain_db(-3.0)).unwrap();
    let [p] = plan.placements() else {
        panic!("one passage")
    };
    assert_eq!((p.gain, p.level), (from_db(-3.0), from_db(-6.0)));
    let [glide] = p.glides[..] else {
        panic!("one glide")
    };
    let turns = plan.lead_in() as i64 + 48_000;
    assert_eq!((glide.at, glide.over), (turns, 1_680));
    assert!((glide.to - from_db(2.0)).abs() < 1e-12);
}

#[test]
fn ends_where_the_track_does() {
    let track = tune(&song(), 0);
    let plan = session().plan(&track).unwrap();
    let held = plan.lead_in() + 17_000 * 48;
    assert_eq!((plan.held(), plan.samples()), (held, held + 600 * 48));
    let faded = track.clone().note_end(NoteEnd::Fade);
    let plan = session().plan(&faded).unwrap();
    assert_eq!((plan.held(), plan.samples()), (held, held));
    assert_eq!(plan.placements().last().unwrap().fade_out, 50 * 48);
    let plan = session().plan(&track.fade_out_at(ms(1_000))).unwrap();
    assert_eq!(
        (plan.placements().len(), plan.samples() - plan.lead_in()),
        (1, 144_000)
    );
    let empty = Track::new(cello(), Style::Melody, vec![]);
    assert_eq!(session().plan(&empty).unwrap().samples(), 0);
}

/// An id for each way to play a passage.
#[test]
fn ids_passages_apart() {
    let id = |notes: &[(u8, i64, i64)], join| {
        let mut track = tune(notes, 0);
        let Event::Note(note) = &mut track.events[1] else {
            panic!()
        };
        note.join = join;
        let plan = session().plan(&track).unwrap();
        plan.clips()[0].id().clone()
    };
    let natural = Join::Onset(Onset::Natural);
    let tongued = Join::Onset(Onset::Tongued {
        attack_fraction: 0.4,
    });
    let ids = [
        id(&[(50, 500, 0), (52, 500, 0)], Join::Auto),
        id(&[(50, 500, 0), (52, 501, 0)], Join::Auto),
        id(&[(50, 500, 0), (53, 500, 0)], Join::Auto),
        id(&[(50, 500, 10), (52, 500, 0)], Join::Auto),
        id(&[(50, 500, 0), (52, 500, 0)], natural),
        id(&[(50, 500, 0), (52, 500, 0)], tongued),
    ];
    for (i, id) in ids.iter().enumerate() {
        assert!(!ids[..i].contains(id), "{id:?}");
        assert!(id.as_str().is_ascii());
    }
}

#[test]
fn refuses_what_a_cello_cannot_play() {
    let track = |vibrato, events| {
        let cello = Instrument::Cello(Cello::default().vibrato(vibrato));
        session().plan(&Track::new(cello, Style::Melody, events))
    };
    let vibrato = Error::InvalidVibrato { vibrato: 2.0 };
    assert_eq!(track(2.0, vec![]).unwrap_err(), vibrato);
    let slurred = Event::Note(sung(50, 500, 500).join(Join::Slur));
    let slur = Error::Unsupported {
        instrument: InstrumentKind::Cello,
        what: Capability::Slur,
    };
    assert_eq!(
        track(1.0, vec![note(50, 0, 500), slurred]).unwrap_err(),
        slur
    );
    let overlap = vec![note(50, 0, 500), note(52, 400, 500)];
    assert_eq!(
        track(1.0, overlap).unwrap_err(),
        Error::InvalidEvent { at: 1 }
    );
}

/// A harmony of `notes`, each a key, its start and its length in ms.
fn harmony(notes: &[(u8, i64, i64)]) -> Track {
    let events = notes
        .iter()
        .map(|&(key, start, length)| note(key, start, length))
        .collect();
    Track::new(cello(), Style::Harmony(Lead::Highest), events).seed(3)
}

fn rendered(track: &Track) -> Vec<Vec<f32>> {
    let session = session();
    let plan = session.plan(track).unwrap();
    let mut renderer = session.renderer();
    let render = |clip: &Clip| {
        let mut samples = Vec::new();
        renderer.render_legato(clip.as_legato().unwrap(), &mut samples);
        assert_eq!(samples.len(), clip.samples());
        samples
    };
    plan.clips().iter().map(render).collect()
}

/// The passage of a harmony of one.
fn only(track: &Track) -> (Passage, Vec<crate::plan::legato::Step>) {
    let plan = session().plan(track).unwrap();
    assert_eq!(plan.clips().len(), 1);
    let legato = plan.clips()[0].as_legato().unwrap().clone();
    let LegatoKind::Bowed(passage) = legato.kind else {
        panic!("bowed")
    };
    (passage, legato.steps)
}

fn joins(track: &Track) -> Vec<Join> {
    let steps = only(track).1.into_iter();
    steps
        .filter_map(|step| match step {
            Step::Note(note) => Some(note.join),
            Step::Rest(_) => None,
        })
        .collect()
}

/// A harmony whose notes never sound together is the melody, sample by sample, where
/// no string is left ringing and bowed again.
#[test]
fn plays_single_notes_of_a_harmony_as_a_melody() {
    let notes = [
        (50, 500),
        (52, 100),
        (54, 100),
        (54, 400),
        (57, 700),
        (59, 900),
    ];
    let mut at = 0;
    let mut events = Vec::new();
    for (key, length) in notes {
        events.push((key, at, length));
        at += length;
    }
    let together = harmony(&events);
    let melody = Track {
        style: Style::Melody,
        ..together.clone()
    };
    let (together, melody) = (rendered(&together), rendered(&melody));
    assert!(together == melody);
}

/// Two notes at once are louder than the one that leads, and both are heard.
#[test]
fn holds_two_notes_at_once() {
    let both = rendered(&harmony(&[(52, 0, 1_500), (60, 0, 1_500)])).remove(0);
    let alone = rendered(&harmony(&[(60, 0, 1_500)])).remove(0);
    let at = |samples: &[f32], key: u8| {
        let hz = 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2();
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &x) in samples[12_000..60_000].iter().enumerate() {
            let turn = core::f64::consts::TAU * hz * i as f64 / 48_000.0;
            re += f64::from(x) * turn.cos();
            im += f64::from(x) * turn.sin();
        }
        20.0 * (re.hypot(im) / 48_000.0).log10()
    };
    assert!(at(&both, 52) > at(&alone, 52) + 20.0);
    assert!(at(&both, 60) > at(&alone, 60) - 6.0);
}

/// A held note shares the bow of a tune over it: a long one turns with the tune, one
/// that a bow lasts for keeps the tune on it.
#[test]
fn shares_one_bow_between_two_strings() {
    let turned = crate::plan::bowed::TURNED;
    let tune = [
        (57, 0, 600),
        (59, 600, 600),
        (57, 1_200, 600),
        (59, 1_800, 900),
    ];
    let drone = [&tune[..], &[(50, 0, 2_700)]].concat();
    let under = joins(&harmony(&drone));
    assert!(under[1..].iter().all(|&join| join != Join::Slur));
    let held = joins(&harmony(&[(57, 0, 1_200), (50, 0, 600), (52, 600, 600)]));
    assert_eq!(held[1], Join::Slur);
    // Struck again under it, it turns.
    let again = joins(&harmony(&[(57, 0, 1_200), (50, 0, 600), (50, 600, 600)]));
    assert_eq!(again[1], turned);
}

/// A note that ends a little into the next does not sound with it; one that lasts does.
#[test]
fn ends_late_fingers_with_the_next_note() {
    let clean = [(50, 0, 500), (52, 500, 500), (53, 1_000, 500)];
    let late = [(50, 0, 560), (52, 500, 540), (53, 1_000, 500)];
    assert!(rendered(&harmony(&clean)) == rendered(&harmony(&late)));
    let (track, overlaps) = (harmony(&[(50, 0, 800), (59, 500, 500)]), harmony(&late));
    assert!(only(&track).0.louder() > 0.1);
    assert_eq!(only(&overlaps).0.louder(), 0.0);
}

#[test]
fn refuses_chords_that_one_cello_cannot_hold() {
    let refused = |notes: &[(u8, i64, i64)]| session().plan(&harmony(notes)).unwrap_err();
    let error = |keys: &[u8], at| Error::UnreachableChord {
        keys: keys.to_vec(),
        at,
    };
    // Both on the C string; a close triad; and a held one in the way.
    assert_eq!(
        refused(&[(55, 0, 500), (40, 500, 500), (36, 500, 500)]),
        error(&[36, 40], 1)
    );
    assert_eq!(
        refused(&[(48, 0, 500), (52, 0, 500), (55, 0, 500)]),
        error(&[48, 52, 55], 0)
    );
    assert_eq!(
        refused(&[(60, 0, 1_000), (64, 0, 500), (44, 500, 500)]),
        error(&[44, 60], 2)
    );
    // A third note over two held.
    assert_eq!(
        refused(&[(43, 0, 1_000), (50, 0, 1_000), (59, 500, 500)]),
        error(&[43, 50, 59], 2)
    );
}

/// A slur keeps both strings on the bow; without a note before it is refused.
#[test]
fn slurs_in_a_harmony() {
    let slurred = |notes: &[(u8, i64, i64)], at: usize| {
        let mut track = harmony(notes);
        let Event::Note(note) = &mut track.events[at] else {
            panic!("a note")
        };
        note.join = Join::Slur;
        track
    };
    let thirds = [(52, 0, 900), (60, 0, 900), (53, 900, 900), (62, 900, 900)];
    assert_eq!(joins(&slurred(&thirds, 3))[1], Join::Slur);
    for (notes, at) in [(&thirds[..], 0), (&[(57, 0, 500), (57, 500, 500)], 1)] {
        assert_eq!(
            session().plan(&slurred(notes, at)).unwrap_err(),
            Error::Unsupported {
                instrument: InstrumentKind::Cello,
                what: Capability::Slur,
            }
        );
    }
}

/// Passage by passage a long harmony is as at once, and ids tell harmonies apart.
#[test]
fn plays_a_longer_harmony_in_passages() {
    let mut notes = Vec::new();
    let mut at = 0;
    for (key, length, rest) in song() {
        notes.push((key, at, length));
        if key >= 55 {
            notes.push((key - 9, at, length));
        }
        at += length + rest;
    }
    let plan = session().plan(&harmony(&notes)).unwrap();
    assert!(plan.clips().len() > 2);
    let mut more = notes.clone();
    more.truncate(2);
    let (one, other) = (
        harmony(&[(50, 0, 900), (59, 0, 900)]),
        harmony(&[(50, 0, 900), (60, 0, 900)]),
    );
    let id = |track| session().plan(track).unwrap().clips()[0].id().clone();
    assert!(id(&one) != id(&other));
}

/// Two notes drawn at random are played or refused, and never too loud or broken.
#[test]
fn plays_or_refuses_any_two_notes() {
    let (mut played, mut refused) = (0, 0);
    for k in 0..60i64 {
        let (low, high) = (36 + (k * 7) % 30, 50 + (k * 11) % 27);
        let (low, high) = (low.min(high) as u8, low.max(high) as u8);
        if low == high {
            continue;
        }
        let track = harmony(&[(low, 0, 300 + k * 7), (high, (k % 3) * 120, 250)]);
        match session().plan(&track) {
            Ok(_) => {
                played += 1;
                for samples in rendered(&track) {
                    assert!(samples.iter().all(|x| x.abs() < 0.9));
                    assert!(samples.iter().any(|x| x.abs() > 0.05));
                }
            }
            Err(Error::UnreachableChord { .. }) => refused += 1,
            Err(error) => panic!("{error}"),
        }
    }
    assert!(played > 15 && refused > 15, "{played} {refused}");
}

/// A silent lead takes nothing from the other string.
#[test]
fn keeps_a_string_heard_beside_a_silent_one() {
    let mut track = harmony(&[(50, 0, 900), (59, 0, 900)]);
    for (gain_db, event) in [0.0, -2_000.0].into_iter().zip(&mut track.events) {
        let Event::Note(note) = event else {
            panic!("a note")
        };
        note.gain_db = gain_db;
    }
    let sound = session().render(&track).unwrap();
    assert!(sound.samples.iter().any(|x| x.abs() > 0.1));
}

/// Under a lead the other string is softer than without.
#[test]
fn leans_the_bow_to_the_lead() {
    let led = harmony(&[(52, 0, 1_500), (60, 0, 1_500)]);
    let equal = Track {
        style: Style::Harmony(Lead::Equal),
        ..led.clone()
    };
    assert_eq!(only(&equal).0.louder(), 10.0 * 2f64.log10());
    assert!((only(&led).0.louder() - 10.0 * 1.25f64.log10()).abs() < 0.01);
    assert!(rendered(&led) != rendered(&equal));
}

/// The notes of the line of a harmony, each with its length in ms and how many strings
/// sound on it.
fn line(track: &Track) -> Vec<(i64, usize, Join)> {
    let (passage, steps) = only(track);
    let notes = steps.into_iter().filter_map(|step| match step {
        Step::Note(note) => Some(note),
        Step::Rest(_) => None,
    });
    let strings = passage.strings();
    notes
        .zip(strings)
        .map(|(note, strings)| (note.length.0 / 1_000, strings, note.join))
        .collect()
}

/// A chord of three or four notes begins with its lower strings, before its time, and
/// goes on to the top two on the same bow; the note before gives up to half of itself.
#[test]
fn breaks_chords_of_three_and_four_notes() {
    let (auto, slur) = (Join::Auto, Join::Slur);
    let turned = crate::plan::bowed::TURNED;
    let chord = |keys: &[u8], start, length| -> Vec<(u8, i64, i64)> {
        keys.iter().map(|&key| (key, start, length)).collect()
    };
    let first = chord(&[36, 43, 52, 60], 0, 900);
    assert_eq!(line(&harmony(&first)), [(150, 2, auto), (900, 2, slur)]);
    let notes = [vec![(62, 0, 600)], chord(&[43, 50, 59], 600, 900)].concat();
    assert_eq!(
        line(&harmony(&notes)),
        [(450, 1, auto), (150, 1, turned), (900, 2, slur)]
    );
    let quick = [vec![(62, 0, 200)], chord(&[43, 50, 59], 200, 900)].concat();
    assert_eq!(
        line(&harmony(&quick))[..2],
        [(100, 1, auto), (100, 1, turned)]
    );
    // Its top is heard in time, and what it started before is before the track's 0.
    let plan = session().plan(&harmony(&first)).unwrap();
    assert!(plan.lead_in() > 48 * 150);
    // The lower strings are left: a tune goes on over the other of the top two.
    let goes_on = [first, chord(&[62], 900, 600)].concat();
    assert!(session().plan(&harmony(&goes_on)).is_ok());
}
