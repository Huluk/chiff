//! Melodies of the cello, in passages.

use super::*;
use crate::plan::legato::Legato;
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
