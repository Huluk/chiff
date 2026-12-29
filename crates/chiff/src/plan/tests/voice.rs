//! Lines of the voice.

use super::*;

/// A melody of a glide, a vowel of its own, a repeat, a short repeat, a
/// rest and a note started anew, and the run of the same notes.
fn song(voice: Voice, seed: u64) -> (Track, Run) {
    let notes = [
        sung(57, 0, 300),
        sung(60, 300, 200).phone(Vowel::O),
        sung(60, 500, 80),
        sung(60, 580, 250),
        sung(62, 1000, 300),
        sung(64, 1300, 301).join(Join::Onset(Onset::Natural)),
    ];
    let hz = |key| crate::plan::tuning::key_hz(key, 0.0, 440.0);
    let anew = Join::Onset(Onset::Natural);
    let steps = vec![
        Step::note(hz(57), ms(300)),
        Step::sung(hz(60), ms(200), Join::Auto, Vowel::O),
        Step::note(hz(60), ms(80)),
        Step::note(hz(60), ms(250)),
        Step::rest(ms(170)),
        Step::note(hz(62), ms(300)),
        Step::joined(hz(64), ms(301), anew),
    ];
    let voice = Instrument::Voice(voice);
    let events = notes.into_iter().map(Event::Note).collect();
    (
        Track::new(voice.clone(), Style::Melody, events).seed(seed),
        Run::new(voice, steps).seed(seed),
    )
}

/// Bit for bit level 1's run of the same notes, held to its peak limit.
#[test]
fn sings_a_melody_as_its_run() {
    let man = Voice::new(Singer::male().persona(3));
    let cases = [
        (Voice::new(Singer::female()), 0),
        (man.clone().blend(VoiceBlend::Among).vibrato(0.5), 9),
        (man.blend(VoiceBlend::Lead).approach_for(ms(200)), 2),
    ];
    for (voice, seed) in cases {
        let (track, run) = song(voice, seed);
        let (plan, mut mix) = mixed(&track);
        crate::synth::run::hold_peak(&mut mix);
        // As much sooner as the voice takes to set in, but where a short note
        // before leaves it too little time.
        let lead_in = plan.lead_in();
        let starts: Vec<u64> = plan.placements().iter().map(|p| p.at).collect();
        assert_eq!(starts[..2], [0, 24_000]);
        assert!((27_840..=27_840 + lead_in).contains(&starts[2]));
        assert_eq!(starts[3..], [48_000, 62_400]);
        let whole = session().renderer().render(&Sound::Run(run)).unwrap();
        assert_eq!(mix.len(), whole.samples.len());
        assert!(mix == whole.samples);
    }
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
