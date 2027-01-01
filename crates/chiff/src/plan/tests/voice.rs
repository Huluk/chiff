//! Lines of the voice.

use super::*;

/// A line ends at a rest and a note started anew, of the pitch before too; a glide, a
/// repeat and a vowel of its own go on in it.
#[test]
fn sings_a_melody_in_lines() {
    let man = Voice::new(Singer::male().persona(3));
    let cases = [
        (Voice::new(Singer::female()), 0),
        (man.clone().blend(VoiceBlend::Among).vibrato(0.5), 9),
        (man.blend(VoiceBlend::Lead).approach_for(ms(200)), 2),
    ];
    for (voice, seed) in cases {
        let notes = [
            sung(57, 0, 300),
            sung(60, 300, 200).phone(Vowel::O),
            sung(60, 500, 80),
            sung(60, 580, 250).join(Join::Onset(Onset::Natural)),
            sung(62, 1000, 300),
            sung(64, 1300, 301).join(Join::Onset(Onset::Natural)),
        ];
        let events = notes.into_iter().map(Event::Note).collect();
        let track = Track::new(Instrument::Voice(voice), Style::Melody, events).seed(seed);
        let plan = session().plan(&track).unwrap();
        // As much sooner as the voice takes to set in, which is less on a repeat where
        // one of the two is short.
        let lead_in = plan.lead_in();
        let starts: Vec<u64> = plan.placements().iter().map(|p| p.at).collect();
        assert_eq!(starts[0], 0);
        assert!((27_840..=27_840 + lead_in).contains(&starts[1]));
        assert_eq!(starts[2..], [48_000, 62_400]);
    }
}

/// A short note before a repeat of its pitch is heard: its break, its fade and the
/// repeat's start together took most of 125 ms, and it was up to 20 dB too soft.
#[test]
fn a_short_repeated_note_is_heard() {
    let level = |seed, notes: &[(i64, i64)]| {
        let notes = notes.iter().map(|&(at, length)| sung(64, at, length));
        let voice = Instrument::Voice(Voice::new(Singer::female()));
        let track = Track::new(voice, Style::Melody, notes.map(Event::Note).collect());
        let (plan, mix) = mixed(&track.seed(seed));
        let from = plan.lead_in() as usize + 500 * 48;
        let note = &mix[from..from + 125 * 48];
        let power: f64 = note.iter().map(|&x| f64::from(x).powi(2)).sum();
        10.0 * (power / note.len() as f64).log10()
    };
    for seed in 0..8 {
        let long = level(seed, &[(0, 1_000)]);
        let short = level(seed, &[(0, 500), (500, 125), (625, 125), (750, 500)]);
        assert!(short > long - 2.0, "{seed}: {short} dB, held {long}");
    }
}

/// A repeated pitch is sung on with a dip, never a silence, which sounded broken; a
/// melody of nothing else may last over the 60 s of a line.
#[test]
fn sings_on_through_a_repeat() {
    let melody = |notes: Vec<TrackNote>| {
        let voice = Instrument::Voice(Voice::new(Singer::female()));
        let events = notes.into_iter().map(Event::Note).collect();
        Track::new(voice, Style::Melody, events).seed(1)
    };
    for length in [125, 500] {
        let notes = (0..4).map(|i| sung(64, i * length, length)).collect();
        let (plan, mix) = mixed(&melody(notes));
        assert_eq!(plan.clips().len(), 1);
        let from = plan.lead_in() as usize + 100 * 48;
        let to = from + (4 * length as usize - 200) * 48;
        let levels = mix[from..to].as_chunks::<480>().0.iter().map(|part| {
            let power: f64 = part.iter().map(|&x| f64::from(x).powi(2)).sum();
            10.0 * (power / 480.0).log10()
        });
        let (low, high) = levels.fold((0.0, -99.0), |(low, high): (f64, f64), level| {
            (low.min(level), high.max(level))
        });
        assert!(
            (6.0..20.0).contains(&(high - low)),
            "{length}: {low} to {high}"
        );
    }
    let plan = session().plan(&melody((0..130).map(|i| sung(64, i * 500, 500)).collect()));
    assert_eq!(plan.unwrap().clips().len(), 2);
    // Nor where the 60 s are reached between two repeats.
    let keys = [64, 64, 65, 67, 69, 67, 65];
    let notes = (0..150).map(|i| sung(keys[i as usize % 7], i * 500, 500));
    assert!(session().plan(&melody(notes.collect())).is_ok());
}

#[test]
fn sings_a_note_alone_as_level_1() {
    let voice = Voice::new(Singer::female()).blend(VoiceBlend::Lead);
    let track = Track::new(
        Instrument::Voice(voice.clone()),
        Style::Single,
        vec![Event::Note(sung(69, 0, 700).phone(Phone::Hum))],
    )
    .seed(4);
    let (_, mix) = mixed(&track);
    let note = Note::new(Instrument::Voice(voice.phone(Phone::Hum)), 440.0, ms(700)).seed(4);
    let alone = session().renderer().render(&Sound::Note(note)).unwrap();
    assert!(mix == alone.samples);
}

/// A line sung twice is one clip; within a line a note's gain is reached
/// as its pitch is.
#[test]
fn sings_a_line_again_and_glides_to_its_gains() {
    let voice = Instrument::Voice(Voice::new(Singer::male()));
    let line = |start| {
        [
            Event::Note(sung(57, start, 400).gain_db(-6.0)),
            Event::Note(sung(60, start + 400, 400)),
        ]
    };
    let events = [line(0), line(1000)].concat();
    let track = Track::new(voice, Style::Melody, events).gain_db(-3.0);
    let plan = session().plan(&track).unwrap();
    assert_eq!(plan.clips().len(), 1);
    assert_eq!(plan.placements().len(), 2);
    let p = &plan.placements()[1];
    let lead_in = plan.lead_in();
    let count = 42_240 + lead_in as usize;
    assert!(lead_in > 0);
    assert!(p.count.abs_diff(count) <= 1, "{}", p.count);
    assert_eq!((p.at, p.fade_out), (48_000, 0));
    assert_eq!((p.gain, p.level), (from_db(-3.0), from_db(-6.0)));
    let [glide] = p.glides[..] else {
        panic!("one glide")
    };
    // Halfway there at the note's start.
    assert!((glide.at - (17_280 + lead_in as i64)).abs() <= 1);
    assert_eq!((glide.over, glide.to), (3_840, 1.0));
    let plan = session().plan(&track.fade_out_at(ms(-1))).unwrap();
    assert_eq!(plan.held() - lead_in, 86_400);
    assert!(plan.samples().abs_diff(lead_in + 90_240) <= 1);
    let voice = Instrument::Voice(Voice::new(Singer::male()));
    for style in [Style::Melody, Style::Single] {
        let track = Track::new(voice.clone(), style.clone(), vec![note(57, 1900, 400)]);
        let plan = session().plan(&track.fade_out_at(ms(0))).unwrap();
        assert_eq!(plan.samples(), 96_000);
        // At the end of time, and past it.
        for (start, sounds) in [(LATEST - 400_000, 1), (LATEST, 0)] {
            let note = TrackNote::new(Pitch::Key(57), Micros(start), ms(400));
            let track = Track::new(voice.clone(), style.clone(), vec![Event::Note(note)]);
            let plan = session().plan(&track).unwrap();
            assert!(plan.placements().len() >= sounds, "{style:?}");
        }
    }
}

#[test]
fn keeps_no_glide_past_a_cut_line() {
    let events = vec![
        Event::Note(sung(57, 0, 1000)),
        Event::Note(sung(60, 1000, 900).gain_db(-3.0)),
        Event::Note(sung(62, 1900, 400).gain_db(-6.0)),
        Event::Note(sung(64, 2300, 400)),
    ];
    let voice = Instrument::Voice(Voice::new(Singer::male()));
    let track = Track::new(voice, Style::Melody, events);
    let glides = |track: &Track| {
        let plan = session().plan(track).unwrap();
        plan.placements()[0].glides.clone()
    };
    let whole = glides(&track);
    assert_eq!(whole.len(), 3);
    assert_eq!(glides(&track.fade_out_at(ms(0))), whole[..2]);
}

#[test]
fn places_no_line_of_no_samples() {
    let plan = |blend| {
        let voice = Voice::new(Singer::male()).blend(blend);
        let note = TrackNote::new(Pitch::Key(57), ms(0), Micros(1));
        let events = vec![Event::Note(note)];
        let track = Track::new(Instrument::Voice(voice), Style::Melody, events);
        session().plan(&track.note_end(NoteEnd::Fade)).unwrap()
    };
    let alone = plan(VoiceBlend::Alone);
    assert_eq!((alone.clips().len(), alone.placements().len()), (0, 0));
    assert_eq!(plan(VoiceBlend::Among).placements().len(), 1);
}
