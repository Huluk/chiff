use crate::instrument::harpsichord;
use crate::plan::rules::{MIN_CLIP, coda};
use crate::plan::{Clip, Placement, Plan, Skip};
use crate::signal::from_db;
use crate::time::samples_for;
use crate::{
    Accent, Capability, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, DataSet, Direction,
    Error, Event, Flute, FluteKind, FluteSound, Guitar, Harp, HarpKind, Harpsichord, Hit,
    Instrument, InstrumentKind, Join, Lead, Metronome, Micros, Note, NoteEnd, Onset, Organ,
    OrganTouch, Phone, Piano, Pitch, PlainTone, Renderer, Run, Session, Singer, Sound, Spread,
    Step, Strength, Style, Track, TrackChord, TrackHit, TrackNote, Tuning, TuningTable, Variation,
    Voice, VoiceBlend, Vowel, VowelFormants, VowelSet,
};

fn ms(ms: i64) -> Micros {
    Micros::from_millis(ms)
}

fn piano() -> Instrument {
    Instrument::Piano(Piano::default())
}

fn guitar() -> Instrument {
    Instrument::Guitar(Guitar::default())
}

fn note(key: u8, start: i64, length: i64) -> Event {
    Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(length)))
}

fn chord(keys: &[u8], start: i64, length: i64) -> TrackChord {
    TrackChord::new(
        keys.iter().map(|&k| Pitch::Key(k)).collect(),
        ms(start),
        ms(length),
    )
}

/// The bits of `key` in equal temperament at A4 = 440 Hz, as an id holds
/// them.
fn bits(key: u8) -> String {
    format!(
        "{:016x}",
        crate::plan::tuning::key_hz(key, 0.0, 440.0).to_bits()
    )
}

fn session() -> Session {
    Session::new(48_000).unwrap()
}

#[test]
fn plans_a_note_alone() {
    let track = Track::new(
        piano(),
        Style::Single,
        vec![Event::Note(
            TrackNote::new(Pitch::Key(69), ms(500), ms(1000)).gain_db(-6.0),
        )],
    )
    .gain_db(-3.0)
    .seed(5)
    .note_end(NoteEnd::Fade);
    let plan = session().plan(&track).unwrap();
    let [clip] = plan.clips() else {
        panic!("one clip")
    };
    assert_eq!(
        clip.id().as_str(),
        "k1-piano-r7-48000-n-407b800000000000-s5"
    );
    assert_eq!(clip.samples(), samples_for(ms(1200), 48_000) as usize);
    let [placement] = plan.placements() else {
        panic!("one placement")
    };
    assert_eq!(placement.clip, 0);
    assert_eq!(placement.at, 24_000);
    assert_eq!(placement.skip, Skip::At(0));
    assert_eq!(placement.count, 48_000);
    assert_eq!(placement.fade_out, 3_840);
    assert_eq!(placement.gain, from_db(-6.0) * from_db(-3.0));
    assert_eq!((placement.level, placement.glides.len()), (1.0, 0));
    assert_eq!(
        (plan.samples(), plan.sample_rate(), plan.fade_out()),
        (72_000, 48_000, None)
    );
    let rendered = session().renderer().render_clip(clip).unwrap();
    let alone = Renderer::new(48_000)
        .unwrap()
        .render(&Sound::Note(Note::new(piano(), 440.0, ms(1100)).seed(5)))
        .unwrap();
    assert_eq!(rendered.held, rendered.samples.len());
    // Up to its coda the clip is the note held on.
    assert_eq!(rendered.samples[..48_000], alone.samples[..48_000]);
    let empty = session()
        .plan(&Track::new(piano(), Style::Single, vec![]))
        .unwrap();
    assert_eq!(
        (
            empty.clips().len(),
            empty.placements().len(),
            empty.samples()
        ),
        (0, 0, 0)
    );
}

#[test]
fn ids_the_flute_by_its_kind_and_vibrato() {
    let id = |flute: Flute| {
        let track = Track::new(
            Instrument::Flute(flute),
            Style::Single,
            vec![note(69, 0, 1000)],
        );
        session().plan(&track).unwrap().clips()[0]
            .id()
            .as_str()
            .to_owned()
    };
    assert_eq!(
        id(Flute::default()),
        "k1-flute_blend_v3ff0000000000000-r6-48000-n-407b800000000000-s0"
    );
    assert_eq!(
        id(Flute::default()
            .sound(FluteSound::Only(FluteKind::Piccolo))
            .vibrato(0.25)),
        "k1-flute_piccolo_v3fd0000000000000-r6-48000-n-407b800000000000-s0"
    );
}

#[test]
fn ids_the_clarinet_by_its_kind() {
    let id = |sound| {
        let track = Track::new(
            Instrument::Clarinet(Clarinet::default().sound(sound)),
            Style::Single,
            vec![note(69, 0, 100)],
        );
        session().plan(&track).unwrap().clips()[0]
            .id()
            .as_str()
            .to_owned()
    };
    for (sound, name) in [
        (ClarinetSound::Blend, "clarinet"),
        (ClarinetSound::Only(ClarinetKind::Bass), "clarinet_bass"),
        (ClarinetSound::Only(ClarinetKind::BFlat), "clarinet_b_flat"),
    ] {
        assert!(id(sound).starts_with(&format!("k1-{name}-r6-")), "{name}");
    }
}

/// A voice's take of seed `LATE` starts after 10 ms, before 101 ms.
#[test]
fn counts_the_samples_each_clip_renders() {
    const LATE: u64 = 1;
    let instruments = [
        Instrument::PlainTone(PlainTone::default()),
        piano(),
        Instrument::Harp(Harp::default()),
        Instrument::Harpsichord(Harpsichord::default()),
        guitar(),
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
        Instrument::Voice(Voice::new(Singer::male())),
        Instrument::Voice(Voice::new(Singer::male()).blend(VoiceBlend::Among)),
    ];
    for rate in [31_999, 44_100] {
        let session = Session::new(rate).unwrap();
        let mut renderer = session.renderer();
        for instrument in &instruments {
            let chords = instrument.supports(Capability::Chord);
            for (length, seed) in [(10, 0), (101, 0), (10, LATE), (101, LATE)] {
                let event = if chords {
                    Event::Chord(
                        chord(&[57, 64], 3, length).spread(Spread::Offsets(vec![ms(0), ms(0)])),
                    )
                } else {
                    note(57, 3, length)
                };
                let track = Track::new(instrument.clone(), Style::Single, vec![event]).seed(seed);
                let track = track.note_end(NoteEnd::Fade);
                let plan = session.plan(&track).unwrap();
                let clip = &plan.clips()[0];
                let samples = renderer.render_clip(clip).unwrap().samples;
                assert_eq!(
                    clip.samples(),
                    samples.len(),
                    "{instrument:?} {rate} {length} {seed}"
                );
                if instrument.kind() == InstrumentKind::Voice {
                    let silent = samples.iter().all(|&s| s == 0.0);
                    assert_eq!(
                        silent,
                        (length, seed) == (10, LATE),
                        "{rate} {length} {seed}"
                    );
                }
            }
        }
    }
}

#[test]
fn starts_a_wind_note_tongued_by_its_join() {
    let tongued = Onset::Tongued {
        attack_fraction: 0.5,
    };
    for instrument in [
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
    ] {
        let plan = |join| {
            let note = TrackNote::new(Pitch::Key(72), ms(0), ms(800)).join(join);
            let track = Track::new(instrument.clone(), Style::Single, vec![Event::Note(note)]);
            session().plan(&track.note_end(NoteEnd::Fade)).unwrap()
        };
        let (auto, joined) = (plan(Join::Auto), plan(Join::Onset(tongued)));
        let tongued_id = format!("-t{:016x}-s0", 0.5f64.to_bits());
        assert_eq!(
            joined.clips()[0].id().as_str(),
            auto.clips()[0].id().as_str().replace("-s0", &tongued_id)
        );
        let hz = crate::plan::tuning::key_hz(72, 0.0, 440.0);
        let alone = Note::new(instrument.clone(), hz, ms(880)).onset(tongued);
        let mut renderer = session().renderer();
        assert_eq!(
            renderer.render_clip(&joined.clips()[0]),
            renderer.render_clip(&Clip::new(Sound::Note(alone), 48_000))
        );
        assert_eq!(plan(Join::Onset(Onset::Natural)), auto);
        let whole = plan(Join::Onset(Onset::Tongued {
            attack_fraction: 1.0,
        }));
        assert_eq!(whole.clips()[0].id(), auto.clips()[0].id());
        assert_eq!(
            renderer.render_clip(&whole.clips()[0]),
            renderer.render_clip(&auto.clips()[0])
        );
    }
}

/// Song 100 bpm, run 143: 15 ms written is 10490 µs, 10489 multiplied by
/// the inverse.
#[test]
fn slurs_a_wind_line_within_its_touching_gap_as_timed() {
    let slurred = |gap: i64| {
        let next = TrackNote::new(Pitch::Key(74), Micros(100_000 + gap), ms(100));
        let events = vec![note(72, 0, 100), Event::Note(next)];
        let flute = Instrument::Flute(Flute::default());
        let track = Track::new(flute, Style::Harmony(Lead::None), events)
            .tempo_factor(f64::from_bits(0x3ff6_e149_2df1_6e15));
        let plan = session().plan(&track).unwrap();
        matches!(plan.placements()[1].skip, Skip::RisingFrom { .. })
    };
    assert_eq!((slurred(10_490), slurred(10_491)), (true, false));
}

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

#[test]
fn keeps_one_clip_per_sound_as_long_as_its_longest_use() {
    let notes = vec![note(60, 1000, 700), note(60, 0, 300), note(62, 500, 200)];
    let harp = Instrument::Harp(Harp::default());
    let plan = session()
        .plan(&Track::new(harp.clone(), Style::Strums, notes.clone()).note_end(NoteEnd::Fade))
        .unwrap();
    assert_eq!(plan.clips().len(), 2);
    assert_eq!(
        plan.clips()[0].samples(),
        samples_for(ms(780), 24_000) as usize * 2
    );
    assert_eq!(
        plan.clips()[1].samples(),
        samples_for(MIN_CLIP, 24_000) as usize * 2
    );
    let ats: Vec<_> = plan
        .placements()
        .iter()
        .map(|p| (p.clip, p.at, p.count, p.fade_out))
        .collect();
    assert_eq!(
        ats,
        [
            (0, 0, 14_400, 1_920),
            (1, 24_000, 9_600, 1_920),
            (0, 48_000, 33_600, 1_920)
        ]
    );
    // The harp ignores the seed: every sound alike is one clip still.
    let varied = Track::new(harp, Style::Strums, notes.clone())
        .variation(Variation::PerSound)
        .note_end(NoteEnd::Fade);
    assert_eq!(session().plan(&varied).unwrap().clips().len(), 2);
    let strums = |events: Vec<Event>, seed| {
        session()
            .plan(
                &Track::new(guitar(), Style::Strums, events)
                    .variation(Variation::PerSound)
                    .seed(seed)
                    .note_end(NoteEnd::Fade),
            )
            .unwrap()
    };
    let varied = strums(notes.clone(), 1);
    assert_eq!(varied.clips().len(), 3);
    let reordered = strums(
        vec![notes[2].clone(), notes[0].clone(), notes[1].clone()],
        1,
    );
    assert_eq!(reordered.clips()[0].id(), varied.clips()[0].id());
    assert_ne!(strums(notes, 2).clips()[0].id(), varied.clips()[0].id());
}

#[test]
fn plays_chords_as_their_instrument_does() {
    let accented = chord(&[60, 64, 67, 72], 0, 1000).accent(Accent::new(0, 6.0));
    let plan = session()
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
    let plan = session()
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
    let plan = session()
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
                format!("k1-clarinet-r6-48000-n-{}-s0", bits(64)),
                4_800,
                50_880
            ),
            (
                format!("k1-clarinet-r6-48000-n-{}-s0", bits(60)),
                19_200,
                36_480
            ),
        ]
    );
    let plan = session()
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
            "k1-guitar_flat_top-r8-48000-c-{}_{}_{}_{}-a0_{:016x}-down-nat-s0",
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
        let plan = session().plan(&empty(Spread::Natural)).unwrap();
        assert_eq!(
            (plan.clips().len(), plan.placements().len(), plan.samples()),
            (0, 0, 0)
        );
        assert_eq!(
            session().plan(&empty(Spread::Offsets(vec![]))),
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

#[test]
fn fades_the_part_out() {
    let track = Track::new(
        guitar(),
        Style::Strums,
        vec![note(60, 0, 3000), note(62, 2500, 500), note(64, 2600, 100)],
    )
    .fade_out_at(ms(500));
    let plan = session().plan(&track).unwrap();
    let fade = plan.fade_out().unwrap();
    assert_eq!((fade.from, fade.over), (24_000, 96_000));
    let counts: Vec<_> = plan.placements().iter().map(|p| (p.at, p.count)).collect();
    assert_eq!(counts, [(0, 120_000)]);
    assert_eq!(plan.clips().len(), 1);
    assert_eq!(plan.samples(), 120_000);
    let cut = Track::new(guitar(), Style::Strums, vec![note(60, 0, 20_000)]).fade_out_at(ms(0));
    let plan = session().plan(&cut).unwrap();
    assert_eq!(
        (plan.placements()[0].count, plan.clips()[0].samples()),
        (96_000, samples_for(ms(2200), 48_000) as usize)
    );
    let tone = Instrument::PlainTone(PlainTone::default());
    let long = Track::new(tone, Style::Melody, vec![note(69, 0, 5000)]).fade_out_at(ms(0));
    let plan = session().plan(&long).unwrap();
    assert_eq!(
        (plan.placements()[0].count, plan.clips()[0].samples()),
        (96_000, samples_for(ms(2020), 48_000) as usize)
    );
    // A tongued note cut before it would go on is its start alone.
    let flute = Instrument::Flute(Flute::default());
    let events = vec![note(72, 0, 2000), note(74, 2000, 1000)];
    let cut = Track::new(flute, Style::Melody, events).fade_out_at(ms(400));
    let plan = session().plan(&cut).unwrap();
    let ids: Vec<_> = plan.clips().iter().map(|l| l.id().as_str()).collect();
    assert_eq!((ids.len(), plan.placements().len()), (2, 2), "{ids:?}");
    assert!(ids[1].ends_with("-start-s0"));
    let before = Track::new(guitar(), Style::Strums, vec![note(60, 0, 100)]).fade_out_at(ms(-5));
    assert_eq!(session().plan(&before).unwrap().fade_out().unwrap().from, 0);
}

/// A note alone on a wind is planned as a melody of that note: tongued
/// where it is short against its attack, as a phrase starts, and with the
/// instrument's own attack where it is long or asks for it.
#[test]
fn starts_a_wind_note_alone_as_a_phrase() {
    let winds = [
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
    ];
    for wind in winds {
        let planned = |style, length, join| {
            let event = Event::Note(TrackNote::new(Pitch::Key(72), ms(0), ms(length)).join(join));
            let plan = session()
                .plan(&Track::new(wind.clone(), style, vec![event]))
                .unwrap();
            let ids: Vec<String> = plan
                .clips()
                .iter()
                .map(|c| c.id().as_str().to_owned())
                .collect();
            (ids, plan.placements().to_vec())
        };
        let natural = Join::Onset(Onset::Natural);
        for length in [60, 150, 1000] {
            assert_eq!(
                planned(Style::Single, length, Join::Auto),
                planned(Style::Melody, length, Join::Auto),
                "{length}"
            );
        }
        let (short, _) = planned(Style::Single, 150, Join::Auto);
        assert!(short.iter().any(|id| id.contains("-start-")), "{short:?}");
        let (asked, _) = planned(Style::Single, 150, natural);
        assert!(asked.iter().all(|id| !id.contains("-start-")), "{asked:?}");
        let (long, _) = planned(Style::Single, 1000, Join::Auto);
        assert_eq!(long, planned(Style::Single, 1000, natural).0);
    }
}

#[test]
fn fades_by_the_instrument_up_to_the_longest_clip() {
    let placed = |instrument, held| {
        let track = Track::new(instrument, Style::Single, vec![note(69, 0, held)]);
        let plan = session().plan(&track.note_end(NoteEnd::Fade)).unwrap();
        let p = &plan.placements()[0];
        (plan.clips()[0].samples(), p.count, p.fade_out)
    };
    let tone = Instrument::PlainTone(PlainTone::default());
    assert_eq!(placed(tone.clone(), 1000), (48_960, 48_000, 2_400));
    assert_eq!(placed(tone, 100), (5_760, 4_800, 2_400));
    let clarinet = Instrument::Clarinet(Clarinet::default());
    assert_eq!(placed(clarinet, 1000), (51_840, 48_000, 2_400));
    for held in [59_950, 60_000] {
        assert_eq!(placed(piano(), held), (2_880_000, 2_880_000, 0), "{held}");
    }
    let flute = Instrument::Flute(Flute::default());
    let melody = Track::new(flute, Style::Melody, vec![note(69, 0, 59_950)]);
    let plan = session().plan(&melody).unwrap();
    let p = plan.placements().last().unwrap();
    assert_eq!((p.count, p.fade_out), (plan.clips()[p.clip].samples(), 0));
}

#[test]
fn plans_starts_far_out_in_order() {
    let far = |start| Event::Note(TrackNote::new(Pitch::Key(62), Micros(start), ms(1000)));
    let sample = |start: i64, rate: u32| (i128::from(start) * i128::from(rate) / 1_000_000) as u64;
    let track = Track::new(
        guitar(),
        Style::Strums,
        vec![note(60, 1000, 100), far(i64::MAX)],
    )
    .note_end(NoteEnd::Fade);
    let ats: Vec<_> = session()
        .plan(&track)
        .unwrap()
        .placements()
        .iter()
        .map(|p| p.at)
        .collect();
    assert_eq!(ats, [48_000, sample(i64::MAX, 48_000)]);
    let fast = Session::new(192_000).unwrap();
    let track = Track::new(piano(), Style::Single, vec![far(48_038_396_025_000)]);
    assert_eq!(fast.plan(&track).unwrap().placements()[0].count, 192_000);
    let faded = Track::new(piano(), Style::Single, vec![]).fade_out_at(Micros(i64::MAX));
    let fade = fast.plan(&faded).unwrap().fade_out().unwrap();
    assert_eq!(fade.from, sample(i64::MAX, 192_000));
    let melody = |instrument, starts: &[i64]| {
        let events = starts.iter().map(|&start| far(start)).collect();
        Track::new(instrument, Style::Melody, events).note_end(NoteEnd::Fade)
    };
    let starts = [i64::MAX - 1_300_000, i64::MAX - 50_000];
    let keyed = |key, start| Event::Note(TrackNote::new(Pitch::Key(key), Micros(start), ms(1000)));
    let events = vec![keyed(60, starts[0]), keyed(62, starts[1])];
    let piano_melody = session()
        .plan(&Track::new(piano(), Style::Melody, events).note_end(NoteEnd::Fade))
        .unwrap();
    let counts: Vec<_> = piano_melody.placements().iter().map(|p| p.count).collect();
    let held = |from: i64| (sample(i64::MAX, 48_000) - sample(from, 48_000)) as usize;
    assert_eq!(counts, starts.map(held));
    assert_eq!(
        session()
            .plan(&melody(piano(), &[i64::MAX, i64::MAX]))
            .err(),
        Some(Error::InvalidEvent { at: 1 })
    );
    let flute = || Instrument::Flute(Flute::default());
    let shifted = |rate: u32, start: i64| {
        let session = Session::new(rate).unwrap();
        let near = session.plan(&melody(flute(), &[0])).unwrap();
        let far = session.plan(&melody(flute(), &[start])).unwrap();
        let moved: Vec<_> = near
            .placements()
            .iter()
            .map(|p| (p.at + sample(start, rate), p.count, p.fade_out))
            .collect();
        let got: Vec<_> = far
            .placements()
            .iter()
            .map(|p| (p.at, p.count, p.fade_out))
            .collect();
        assert_eq!(got, moved, "{rate} {start}");
    };
    shifted(192_000, 48_038_396_025_000);
    shifted(48_000, 192_153_584_102_000);
    // Microseconds since 1970.
    let start = 1_766_000_000_000_000;
    let harmony = |start| {
        let track = melody(piano(), &[start, start + 1_000_000]);
        let plan = session().plan(&Track {
            style: Style::Harmony(Lead::Highest),
            ..track
        });
        let plan = plan.unwrap().placements().to_vec();
        plan.iter().map(|p| (p.at, p.count)).collect::<Vec<_>>()
    };
    let near = harmony(0).into_iter();
    let moved: Vec<_> = near
        .map(|(at, n)| (at + sample(start, 48_000), n))
        .collect();
    assert_eq!((harmony(start), moved.len()), (moved, 2));
    let end = session().plan(&melody(flute(), &[i64::MAX])).unwrap();
    assert!(end.placements().iter().all(|p| p.count == 0));
}

#[test]
fn gives_the_placements_of_a_stretch() {
    let track = Track::new(
        guitar(),
        Style::Strums,
        vec![
            note(60, 0, 2000),
            note(62, 500, 100),
            note(64, 1000, 100),
            note(65, 3000, 100),
        ],
    )
    .note_end(NoteEnd::Fade);
    let plan = session().plan(&track).unwrap();
    let ats = |a: u64, b: u64| {
        plan.placements_in(a..b)
            .iter()
            .map(|p| p.at)
            .collect::<Vec<_>>()
    };
    assert_eq!(ats(0, 1), [0]);
    assert_eq!(ats(30_000, 49_000), [0, 24_000, 48_000]);
    assert_eq!(ats(96_000, 144_001), [144_000]);
    assert_eq!(ats(100_000, 100_000), Vec::<u64>::new());
    assert_eq!(ats(50_000, 50_000), Vec::<u64>::new());
    assert_eq!(ats(60_000, 40_000), Vec::<u64>::new());
    assert_eq!(ats(200_000, 300_000), Vec::<u64>::new());
}

#[test]
fn tunes_by_the_session() {
    let mut offsets = [0.0; 12];
    offsets[9] = 10.0;
    let session = session()
        .a4(415.0)
        .tuning(Tuning::Table(TuningTable::twelve(offsets)));
    let hz = |session: &Session, pitch| match session
        .plan(&Track::new(
            piano(),
            Style::Single,
            vec![Event::Note(TrackNote::new(pitch, ms(0), ms(10)))],
        ))
        .unwrap()
        .clips()[0]
        .sound()
    {
        Sound::Note(note) => note.hz,
        _ => unreachable!(),
    };
    let ten_cents = crate::plan::tuning::key_hz(69, 10.0, 415.0);
    assert_eq!(hz(&session, Pitch::Key(69)), ten_cents);
    assert_eq!(
        hz(&session, Pitch::Key(81)),
        crate::plan::tuning::key_hz(81, 10.0, 415.0)
    );
    assert_eq!(
        hz(
            &session,
            Pitch::Exact {
                key: 69,
                cents: 0.0
            }
        ),
        415.0
    );
    assert_eq!(
        hz(
            &session,
            Pitch::Exact {
                key: 69,
                cents: 10.0
            }
        ),
        ten_cents
    );
}

#[test]
fn refuses_parts_in_order() {
    let track = |instrument: Instrument, style, events| Track::new(instrument, style, events);
    let alone = |events| track(piano(), Style::Single, events);
    let one = |event: Event| alone(vec![event]);
    let pn = |n: TrackNote| one(Event::Note(n));
    let pc = |c: TrackChord| one(Event::Chord(c));
    let key = |k| TrackNote::new(Pitch::Key(k), ms(0), ms(100));
    let unsupported = |instrument, what| Error::Unsupported { instrument, what };
    let wavering = |n: TrackNote| {
        let flute = Instrument::Flute(Flute::default().vibrato(1.5));
        track(flute, Style::Single, vec![Event::Note(n)])
    };
    let cases = [
        (
            track(Instrument::Organ(Organ::default()), Style::Strums, vec![]),
            unsupported(InstrumentKind::Organ, Capability::Strums),
        ),
        (
            track(
                Instrument::Organ(Organ::default()),
                Style::Harmony(Lead::None),
                vec![note(60, 0, 100)],
            ),
            Error::MissingData(DataSet::Organ),
        ),
        (
            track(
                Instrument::Organ(Organ::default().touch(OrganTouch::Articulated)),
                Style::Melody,
                vec![note(60, 0, 100)],
            ),
            Error::MissingData(DataSet::Organ),
        ),
        (
            track(
                Instrument::Voice(Voice::new(Singer::female())),
                Style::Harmony(Lead::Highest),
                vec![],
            ),
            unsupported(InstrumentKind::Voice, Capability::Harmony),
        ),
        (
            track(Instrument::Claves(Claves::default()), Style::Melody, vec![]),
            unsupported(InstrumentKind::Claves, Capability::Melody),
        ),
        (
            track(
                piano(),
                Style::Harmony(Lead::Highest),
                vec![Event::Chord(
                    chord(&[60, 64], 0, 100).direction(Direction::Falling),
                )],
            ),
            unsupported(InstrumentKind::Piano, Capability::Harmony),
        ),
        (
            track(
                piano(),
                Style::Harmony(Lead::Highest),
                vec![Event::Chord(
                    chord(&[60, 200], 0, 100).direction(Direction::Falling),
                )],
            ),
            Error::InvalidKey {
                key: 200,
                at: Some(0),
            },
        ),
        (
            track(Instrument::Claves(Claves::default()), Style::Single, vec![]),
            unsupported(InstrumentKind::Claves, Capability::Note),
        ),
        (
            track(
                Instrument::Organ(Organ::default()),
                Style::Melody,
                vec![note(60, 0, 100)],
            ),
            Error::MissingData(DataSet::Organ),
        ),
        (
            track(
                Instrument::Voice(Voice::new(Singer::female())),
                Style::Single,
                vec![Event::Chord(chord(&[60, 64], 0, 100))],
            ),
            unsupported(InstrumentKind::Voice, Capability::Chord),
        ),
        (
            alone(vec![note(60, 0, 100), note(200, -1, 0)]),
            Error::InvalidEvent { at: 1 },
        ),
        (
            track(
                Instrument::Flute(Flute::default().vibrato(1.5)),
                Style::Single,
                vec![note(200, -1, 0)],
            ),
            Error::InvalidStart {
                start: ms(-1),
                at: 0,
            },
        ),
        (
            track(
                Instrument::Flute(Flute::default().vibrato(1.5)),
                Style::Single,
                vec![],
            ),
            Error::InvalidVibrato { vibrato: 1.5 },
        ),
        (
            pn(TrackNote::new(Pitch::Key(200), ms(-1), ms(0))),
            Error::InvalidStart {
                start: ms(-1),
                at: 0,
            },
        ),
        (
            track(
                piano(),
                Style::Melody,
                vec![note(60, 0, 100), Event::Chord(chord(&[60, 64], -1, 100))],
            ),
            Error::InvalidEvent { at: 1 },
        ),
        (
            track(
                Instrument::Flute(Flute::default().vibrato(1.5)),
                Style::Melody,
                vec![note(74, 50, 100), note(72, 0, 100)],
            ),
            Error::InvalidEvent { at: 0 },
        ),
        (
            track(
                Instrument::Flute(Flute::default()),
                Style::Melody,
                vec![
                    note(72, 0, 100),
                    Event::Note(TrackNote::new(Pitch::Key(74), ms(100), ms(100)).join(Join::Slur)),
                ],
            ),
            unsupported(InstrumentKind::Flute, Capability::Slur),
        ),
        (
            track(
                Instrument::Clarinet(Clarinet::default()),
                Style::Harmony(Lead::Highest),
                vec![],
            )
            .tempo_factor(0.0),
            Error::InvalidTempoFactor { tempo_factor: 0.0 },
        ),
        (
            pn(key(200).gain_db(48.5)),
            Error::InvalidGain {
                gain_db: 48.5,
                at: Some(0),
            },
        ),
        (
            pn(key(200).weight(1.5)),
            Error::InvalidWeight { weight: 1.5, at: 0 },
        ),
        (
            pn(key(60).join(Join::Slur)),
            unsupported(InstrumentKind::Piano, Capability::Slur),
        ),
        (
            pn(key(60).join(Join::Onset(Onset::Tongued {
                attack_fraction: 0.5,
            }))),
            unsupported(InstrumentKind::Piano, Capability::Tongued),
        ),
        (
            pn(key(60).join(Join::Onset(Onset::Natural))),
            unsupported(InstrumentKind::Piano, Capability::Run),
        ),
        (
            track(
                Instrument::Flute(Flute::default()),
                Style::Single,
                vec![Event::Note(key(72).join(Join::Slur))],
            ),
            unsupported(InstrumentKind::Flute, Capability::Slur),
        ),
        (
            wavering(key(72).join(Join::Onset(Onset::Tongued {
                attack_fraction: 0.0,
            }))),
            Error::InvalidOnset {
                attack_fraction: 0.0,
                at: Some(0),
            },
        ),
        (
            pn(key(200).join(Join::Slur)),
            Error::InvalidKey {
                key: 200,
                at: Some(0),
            },
        ),
        (
            pn(TrackNote::new(
                Pitch::Exact {
                    key: 128,
                    cents: 0.0,
                },
                ms(0),
                ms(0),
            )),
            Error::InvalidKey {
                key: 128,
                at: Some(0),
            },
        ),
        (
            pn(TrackNote::new(Pitch::Key(127), ms(0), ms(0))),
            Error::InvalidPitch {
                hz: crate::plan::tuning::key_hz(127, 0.0, 440.0),
                at: Some(0),
            },
        ),
        (
            wavering(TrackNote::new(
                Pitch::Exact {
                    key: 0,
                    cents: -4000.0,
                },
                ms(0),
                ms(0),
            )),
            Error::InvalidPitch {
                hz: crate::plan::tuning::key_hz(0, -4000.0, 440.0),
                at: Some(0),
            },
        ),
        (
            wavering(TrackNote::new(Pitch::Key(72), ms(0), ms(0))),
            Error::InvalidLength {
                length: ms(0),
                at: Some(0),
            },
        ),
        (
            pn(TrackNote::new(Pitch::Key(60), ms(0), ms(60_001))),
            Error::InvalidLength {
                length: ms(60_001),
                at: Some(0),
            },
        ),
        (
            pc(chord(&[60, 64], 0, 100).accent(Accent::new(2, 0.0))),
            Error::AccentOutOfRange { index: 2, notes: 2 },
        ),
        (
            pc(chord(&[60, 64], 0, 100).accent(Accent::new(1, 49.0))),
            Error::InvalidBoost { boost_db: 49.0 },
        ),
        (
            pc(chord(&[60, 64], 0, 100).spread(Spread::Offsets(vec![ms(0), ms(100)]))),
            Error::InvalidSpread { at: Some(0) },
        ),
        (
            pc(chord(&[60, 64], 0, 100).spread(Spread::Offsets(vec![ms(10), ms(20)]))),
            Error::InvalidSpread { at: Some(0) },
        ),
        (
            pc(chord(&[], 0, 0)),
            Error::InvalidLength {
                length: ms(0),
                at: Some(0),
            },
        ),
        (
            track(
                guitar(),
                Style::Strums,
                vec![note(60, 0, 100), Event::Chord(chord(&[60, 64], 0, 10))],
            ),
            Error::InvalidSpread { at: Some(1) },
        ),
        (
            alone(vec![note(200, 0, 100)]).gain_db(f64::INFINITY),
            Error::InvalidKey {
                key: 200,
                at: Some(0),
            },
        ),
        (
            alone(vec![note(60, 0, 100)]).gain_db(f64::INFINITY),
            Error::InvalidGain {
                gain_db: f64::INFINITY,
                at: None,
            },
        ),
    ];
    for (track, error) in cases {
        assert_eq!(session().plan(&track), Err(error));
    }
    let good = alone(vec![note(60, 0, 100)]);
    assert_eq!(session().a4(0.0).plan(&good), Err(Error::InvalidA4(0.0)));
    let mut offsets = [0.0; 12];
    offsets[2] = f64::NAN;
    let table = Tuning::Table(TuningTable::twelve(offsets));
    assert_eq!(
        session().tuning(table).plan(&good),
        Err(Error::InvalidTuning {
            line: 3,
            what: "offset not finite"
        })
    );
    assert_eq!(Session::new(7), Err(Error::InvalidSampleRate(7)));
    let plan = session().plan(&good).unwrap();
    assert_eq!(
        Renderer::new(44_100).unwrap().render_clip(&plan.clips()[0]),
        Err(Error::InvalidSampleRate(44_100))
    );
}

#[test]
fn starts_at_a_rising_zero_crossing() {
    let clip = [0.5, -0.5, -0.1, 0.0, 0.3, -0.2, 0.4];
    let start = |skip: Skip, clip: &[f32]| skip.find(clip.len(), |i| clip[i]);
    assert_eq!(start(Skip::At(4), &clip), 4);
    assert_eq!(start(Skip::RisingFrom { from: 0, within: 6 }, &clip), 3);
    assert_eq!(start(Skip::RisingFrom { from: 4, within: 2 }, &clip), 6);
    assert_eq!(start(Skip::RisingFrom { from: 4, within: 1 }, &clip), 4);
    assert_eq!(
        start(
            Skip::RisingFrom {
                from: 5,
                within: 99
            },
            &clip
        ),
        6
    );
    assert_eq!(
        start(
            Skip::RisingFrom {
                from: 0,
                within: usize::MAX
            },
            &[]
        ),
        0
    );
}

/// Two renders of one id agree, bit for bit, up to where the shorter's
/// coda begins, from the shortest a clip is rendered for on.
#[test]
fn renders_of_an_id_agree_up_to_the_shorter_coda() {
    let shortest = MIN_CLIP.0 / 1000;
    let tongued = Onset::Tongued {
        attack_fraction: 0.5,
    };
    let instruments = [
        (piano(), Onset::Natural),
        (Instrument::Harp(Harp::default()), Onset::Natural),
        (guitar(), Onset::Natural),
        (
            Instrument::Guitar(Guitar::default().kind(crate::GuitarKind::Classical)),
            Onset::Natural,
        ),
        (
            Instrument::Harpsichord(Harpsichord::default()),
            Onset::Natural,
        ),
        (Instrument::Flute(Flute::default()), Onset::Natural),
        (Instrument::Flute(Flute::default()), tongued),
        (Instrument::PlainTone(PlainTone::default()), Onset::Natural),
        (Instrument::Clarinet(Clarinet::default()), Onset::Natural),
        (Instrument::Clarinet(Clarinet::default()), tongued),
    ];
    for (rate, hz, chords) in [
        (48_000, 82.4, false),
        (48_000, 110.0, true),
        (44_100, 440.0, true),
    ] {
        let mut renderer = Renderer::new(rate).unwrap();
        for (instrument, onset) in &instruments {
            let note = |length| {
                let note = Note::new(instrument.clone(), hz, ms(length));
                Sound::Note(note.seed(3).onset(*onset))
            };
            let chord = |length| {
                let hz = vec![196.0, 246.9, 293.7, 392.0];
                Sound::Chord(crate::Chord::new(instrument.clone(), hz, ms(length)))
            };
            let mut sounds: Vec<&dyn Fn(i64) -> Sound> = vec![&note];
            if chords && instrument.supports(Capability::Chord) {
                sounds.push(&chord);
            }
            for sound in sounds {
                let mut render = |length| renderer.render(&sound(length)).unwrap().samples;
                let (a, b) = (render(shortest), render(1_600));
                let coda = coda(instrument.kind()).0 / 1000;
                let shared = samples_for(ms(shortest - coda), rate) as usize;
                assert_eq!(
                    a[..shared],
                    b[..shared],
                    "{instrument:?} {onset:?} {rate} {hz}"
                );
            }
        }
    }
}

/// A melody on the winds mixed by the formula sounds as level 1's run of
/// its notes, but within the crossfades of tongued notes going on (A13):
/// a quick note tongued, one going on, a slur of short notes, a repeat, a
/// rest and a note tongued by its join. Each note of
/// `Variation::PerSound` has clips of its own.
#[test]
fn plans_a_wind_melody_as_its_run() {
    use crate::{Run, Step};
    let notes = [
        (72, 0, 300),
        (74, 300, 900),
        (76, 1200, 100),
        (77, 1300, 400),
        (77, 1700, 300),
        (72, 2300, 700),
    ];
    let tongued = Join::Onset(Onset::Tongued {
        attack_fraction: 0.5,
    });
    for (instrument, counted) in [
        (Instrument::Flute(Flute::default()), (8, 5, 2)),
        (Instrument::Clarinet(Clarinet::default()), (7, 4, 2)),
    ] {
        let empty = Track::new(instrument.clone(), Style::Melody, vec![]);
        assert!(session().plan(&empty).unwrap().placements().is_empty());
        let mut events: Vec<Event> = notes.iter().map(|&(k, s, l)| note(k, s, l)).collect();
        events[5] = Event::Note(TrackNote::new(Pitch::Key(72), ms(2300), ms(700)).join(tongued));
        let twice = Track::new(
            instrument.clone(),
            Style::Melody,
            vec![note(74, 0, 500), note(74, 1000, 500)],
        );
        let clips = |track: Track| session().plan(&track).unwrap().clips().len();
        assert_eq!(clips(twice.clone()), 1);
        assert_eq!(clips(twice.variation(Variation::PerSound)), 2);
        let track = Track::new(instrument.clone(), Style::Melody, events);
        let plan = session().plan(&track).unwrap();
        let mut renderer = session().renderer();
        let rendered: Vec<Vec<f32>> = plan
            .clips()
            .iter()
            .map(|clip| renderer.render_clip(clip).unwrap().samples)
            .collect();
        for (clip, samples) in plan.clips().iter().zip(&rendered) {
            assert_eq!(clip.samples(), samples.len(), "{:?}", clip.id());
        }
        let starts = plan
            .clips()
            .iter()
            .filter(|l| l.id().as_str().contains("-start"));
        let goes_on = plan.placements().iter().filter(|p| p.goes_on.is_some());
        assert_eq!(
            (plan.clips().len(), starts.count(), goes_on.count()),
            counted,
            "{instrument:?}"
        );
        let clips: Vec<&[f32]> = rendered.iter().map(Vec::as_slice).collect();
        let mixed = crate::plan::mix::span(plan.placements(), None, &clips, 0, plan.samples());
        let mut steps = Vec::new();
        let mut end = 0;
        for (k, (key, start, length)) in notes.into_iter().enumerate() {
            if start > end {
                steps.push(Step::rest(ms(start - end)));
            }
            let hz = crate::plan::tuning::key_hz(key, 0.0, 440.0);
            let join = if k == 5 { tongued } else { Join::Auto };
            steps.push(Step::joined(hz, ms(length), join));
            end = start + length;
        }
        let run = renderer
            .render(&Sound::Run(Run::new(instrument, steps)))
            .unwrap()
            .samples;
        let peak = crate::synth::loudness::MAX_PEAK;
        assert!(
            run.iter().all(|&s| f64::from(s.abs()) < peak),
            "held to its peak"
        );
        assert!(mixed == run, "{counted:?}");
    }
}

#[test]
fn plays_a_melody_one_note_after_another() {
    let notes = [
        (60, 0, 500),
        (62, 500, 500),
        (62, 1000, 500),
        (64, 1700, 300),
        (64, 2100, 200),
        (65, 2300, 80),
        (65, 2380, 100),
        (65, 2480, 60),
        (65, 2560, 100),
    ];
    let mut events: Vec<Event> = notes.iter().map(|&(k, s, l)| note(k, s, l)).collect();
    events[0] = Event::Note(TrackNote::new(Pitch::Key(60), ms(0), ms(500)).gain_db(-3.0));
    // Where each note stops, as Tontreffer's SequenceRequest has it: on
    // the piano and the harp 60 ms into the next and through a rest up to
    // it; before a repeat 50 ms early, or a quarter of the time between
    // two starts close together; on the plain tone where it ends before
    // a rest.
    let strings = [560, 950, 1760, 2050, 2360, 2360, 2455, 2540, 2660];
    let cases = [
        (piano(), strings, 80),
        (Instrument::Harp(Harp::default()), strings, 80),
        (
            Instrument::PlainTone(PlainTone::default()),
            [500, 950, 1500, 2000, 2300, 2360, 2455, 2540, 2660],
            50,
        ),
    ];
    for (instrument, stops, release) in cases {
        let empty = Track::new(instrument.clone(), Style::Melody, vec![]);
        let plan = session().plan(&empty).unwrap();
        assert_eq!((plan.clips().len(), plan.placements().len()), (0, 0));
        let track = Track::new(instrument.clone(), Style::Melody, events.clone())
            .gain_db(-6.0)
            .note_end(NoteEnd::Fade);
        let plan = session().plan(&track).unwrap();
        assert_eq!(plan.clips().len(), 4, "{instrument:?}");
        let placed: Vec<_> = plan
            .placements()
            .iter()
            .map(|p| (p.at, p.count, p.fade_out, p.gain))
            .collect();
        let wanted: Vec<_> = notes
            .iter()
            .zip(stops)
            .map(|(&(_, start, _), stop)| {
                let count = 48 * (stop - start) as usize;
                let gain = if start == 0 { from_db(-3.0) } else { 1.0 };
                (
                    48 * start as u64,
                    count,
                    (48 * release).min(count),
                    gain * from_db(-6.0),
                )
            })
            .collect();
        assert_eq!(placed, wanted, "{instrument:?}");
        let clips: Vec<_> = plan.placements().iter().map(|p| p.clip).collect();
        assert_eq!(clips, [0, 1, 1, 2, 2, 3, 3, 3, 3]);
        let faded = session().plan(&track.fade_out_at(ms(0))).unwrap();
        let counts: Vec<_> = faded.placements().iter().map(|p| p.count).collect();
        assert_eq!(
            counts[..3],
            placed.iter().map(|p| p.1).collect::<Vec<_>>()[..3]
        );
        assert_eq!(counts[3..], [48 * 300]);
    }
}

fn harpsichord() -> Instrument {
    Instrument::Harpsichord(Harpsichord::default())
}

/// `track`'s plan mixed by the formula, from its rendered clips.
fn mixed(track: &Track) -> (Plan, Vec<f32>) {
    let session = session();
    let plan = session.plan(track).unwrap();
    let mut renderer = session.renderer();
    let clips: Vec<Vec<f32>> = plan
        .clips()
        .iter()
        .map(|clip| {
            let samples = renderer.render_clip(clip).unwrap().samples;
            assert_eq!(samples.len(), clip.samples(), "{:?}", clip.id());
            samples
        })
        .collect();
    let clips: Vec<&[f32]> = clips.iter().map(Vec::as_slice).collect();
    let out = crate::plan::mix::span(
        plan.placements(),
        plan.fade_out(),
        &clips,
        0,
        plan.samples(),
    );
    (plan, out)
}

/// Where each placement starts, how long it sounds, its fade and whether
/// it is a release, in ms.
fn sounds(plan: &Plan) -> Vec<(u64, u64, u64, bool)> {
    plan.placements()
        .iter()
        .map(|p| {
            (
                p.at / 48,
                p.count as u64 / 48,
                p.fade_out as u64 / 48,
                p.release,
            )
        })
        .collect()
}

/// A melody's notes: each held unfaded to its written end or to before a
/// repeat, not into the next note nor through a rest, its release after it,
/// up to a new stroke of its key; the held clips keep their ids and
/// lengths.
#[test]
fn releases_the_notes_of_a_melody() {
    let events = vec![
        note(60, 0, 500),
        note(62, 500, 500),
        note(62, 1000, 500),
        note(62, 1500, 30),
        note(62, 1530, 500),
        note(60, 2030, 500),
        note(64, 3000, 500),
    ];
    let track = Track::new(harpsichord(), Style::Melody, events);
    let faded = session().plan(&track.clone().note_end(NoteEnd::Fade));
    let faded = faded.unwrap();
    let released = session().plan(&track).unwrap();
    assert_eq!(
        sounds(&faded),
        [
            (0, 560, 80, false),
            (500, 450, 80, false),
            (1000, 450, 80, false),
            (1500, 22, 22, false),
            (1530, 560, 80, false),
            (2030, 1030, 80, false),
            (3000, 500, 80, false),
        ]
    );
    let length = |key: u8| {
        let hz = crate::plan::tuning::key_hz(key, 0.0, 440.0);
        harpsichord::release::length(hz).0 as u64 / 1000
    };
    assert_eq!((length(60), length(62)), (400, 400));
    assert_eq!(
        sounds(&released),
        [
            (0, 500, 0, false),
            (500, 400, 0, true),
            (500, 450, 0, false),
            (950, 50, 10, true),
            (1000, 450, 0, false),
            (1450, 50, 10, true),
            // Struck again too soon: its fade stays.
            (1500, 22, 22, false),
            (1530, 500, 0, false),
            (2030, 400, 0, true),
            (2030, 500, 0, false),
            (2530, 400, 0, true),
            (3000, 500, 0, false),
            (3500, 400, 0, true),
        ]
    );
    let held: Vec<_> = released
        .clips()
        .iter()
        .filter(|clip| !clip.id().as_str().contains("-rel-"))
        .collect();
    assert_eq!(held, faded.clips().iter().collect::<Vec<_>>());
    // Two notes held as long share a release; none is worth keeping.
    assert_eq!(released.clips().len(), 3 + 4);
    for p in released.placements() {
        let clip = &released.clips()[p.clip];
        assert_eq!(clip.id().as_str().contains("-rel-"), p.release);
    }
    let without: Vec<_> = released
        .placements()
        .iter()
        .filter(|p| !p.release)
        .collect();
    for (p, faded) in without.into_iter().zip(faded.placements()) {
        assert_eq!((p.at, p.gain), (faded.at, faded.gain));
        assert!(p.count <= faded.count);
    }
}

/// Each note of [`Lead::Equal`] sounds at its own gain, however many sound
/// with it.
#[test]
fn keeps_the_balance_of_a_harmony_of_equals() {
    let played = |key, start, length, gain_db| {
        let note = TrackNote::new(Pitch::Key(key), ms(start), ms(length));
        Event::Note(note.gain_db(gain_db))
    };
    let events = vec![
        played(48, 0, 400, -12.0),
        played(64, 0, 400, 0.0),
        played(67, 10, 390, -3.0),
        played(64, 400, 400, -6.0),
        played(72, 400, 400, 2.0),
    ];
    let harp = Instrument::Harp(Harp::default());
    for instrument in [piano(), guitar(), harp, harpsichord()] {
        let track = Track::new(instrument, Style::Harmony(Lead::Equal), events.clone());
        let plan = session().plan(&track).unwrap();
        let mut gains: Vec<(u64, f64)> = plan
            .placements()
            .iter()
            .filter(|p| !p.release)
            .map(|p| (p.at / 48, p.gain * p.level))
            .collect();
        gains.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut want = [(0, -12.0), (0, 0.0), (10, -3.0), (400, -6.0), (400, 2.0)]
            .map(|(at, db)| (at, from_db(db)));
        want.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(gains, want);
    }
}

/// A harmony's notes are let go at their written ends, before a new stroke
/// of their key earlier, also where no line leads.
#[test]
fn releases_the_notes_of_a_harmony_and_a_note_alone() {
    let plan = |style, events| {
        let track = Track::new(harpsichord(), style, events).note_end(NoteEnd::Release);
        session().plan(&track).unwrap()
    };
    let chord = |start| Event::Chord(chord(&[60, 64], start, 500));
    let blocks = plan(Style::Harmony(Lead::None), vec![chord(0), chord(500)]);
    assert_eq!(
        sounds(&blocks),
        [
            (0, 450, 0, false),
            (0, 450, 0, false),
            (450, 50, 10, true),
            (450, 50, 10, true),
            (500, 500, 0, false),
            (500, 500, 0, false),
            (1000, 400, 0, true),
            (1000, 400, 0, true),
        ]
    );
    let led = plan(Style::Harmony(Lead::Highest), vec![chord(0), chord(500)]);
    assert_eq!(
        sounds(&led)[..4],
        [
            (0, 450, 0, false),
            (0, 450, 0, false),
            (450, 50, 10, true),
            (450, 50, 10, true),
        ]
    );
    for p in led.placements().iter().filter(|p| p.release) {
        let held = led.placements().iter().find(|held| {
            held.at + held.count as u64 == p.at && (held.gain, held.level) == (p.gain, p.level)
        });
        assert!(held.is_some(), "as loud as its note");
    }
    let alone = plan(Style::Single, vec![chord(100)]);
    assert_eq!(sounds(&alone), [(100, 500, 0, false), (600, 400, 0, true)]);
}

/// The piano's notes are let go as the harpsichord's, a key without a
/// damper ringing on up to its next stroke.
#[test]
fn releases_the_notes_of_a_piano() {
    let events = vec![note(60, 0, 300), note(96, 300, 300), note(96, 1300, 300)];
    let track = Track::new(piano(), Style::Harmony(Lead::Highest), events);
    let plan = session().plan(&track.note_end(NoteEnd::Release)).unwrap();
    assert_eq!(
        sounds(&plan),
        [
            (0, 300, 0, false),
            (300, 300, 0, true),
            (300, 300, 0, false),
            (600, 700, 10, true),
            (1300, 300, 0, false),
            (1600, 2000, 0, true),
        ]
    );
}

/// With the pedal down a note is held to where it comes up or its key is
/// struck again, and sounds so where it is down for at least half of it.
#[test]
fn holds_the_notes_of_a_piano_by_its_pedal() {
    let events = vec![
        note(48, 0, 300),
        note(60, 200, 200),
        note(60, 600, 400),
        note(64, 1000, 500),
        note(65, 1500, 500),
        note(67, 1900, 500),
    ];
    let track = |instrument, style, pedal| {
        Track::new(instrument, style, events.clone())
            .pedal(pedal)
            .note_end(NoteEnd::Fade)
    };
    let spans = vec![
        (ms(1000), ms(1500)),
        (ms(100), ms(700)),
        (ms(500), ms(1000)),
        (ms(2100), ms(2100)),
        (ms(2300), ms(3000)),
    ];
    let ids = |plan: &Plan| -> Vec<bool> {
        let down = |p: &Placement| plan.clips()[p.clip].id().as_str().contains("piano_pedal");
        plan.placements().iter().map(down).collect()
    };
    let style = Style::Harmony(Lead::None);
    let plan = track(piano(), style.clone(), spans.clone()).note_end(NoteEnd::Release);
    let plan = session().plan(&plan).unwrap();
    let held: Vec<_> = plan.placements().iter().zip(ids(&plan)).collect();
    let held: Vec<_> = held
        .iter()
        .filter(|(p, _)| !p.release)
        .map(|(p, down)| (p.at / 48, p.count / 48, *down))
        .collect();
    assert_eq!(
        held,
        [
            (0, 1000, true),
            (200, 400, true),
            (600, 400, true),
            (1000, 500, true),
            (1500, 500, false),
            (1900, 1100, true),
        ]
    );
    let faded = track(piano(), Style::Harmony(Lead::Highest), spans.clone());
    let faded = session().plan(&faded).unwrap();
    assert_eq!(ids(&faded), [true, true, true, true, false, true]);
    assert!(faded.placements().iter().all(|p| p.fade_out > 0));
    let plain = track(piano(), style.clone(), Vec::new());
    let empty = track(piano(), style.clone(), vec![(ms(5), ms(5)), (ms(9), ms(1))]);
    assert_eq!(session().plan(&plain), session().plan(&empty));
    let without = |instrument: Instrument| {
        let pedalled = track(instrument.clone(), style.clone(), spans.clone());
        let plain = track(instrument, style.clone(), Vec::new());
        assert_eq!(session().plan(&pedalled), session().plan(&plain));
    };
    without(harpsichord());
    without(guitar());
    let long = Track::new(piano(), Style::Single, vec![note(60, 0, 500)]).note_end(NoteEnd::Fade);
    let long = session()
        .plan(&long.pedal(vec![(ms(0), ms(90_000))]))
        .unwrap();
    assert_eq!(long.samples(), 60 * 48_000);
    // As long as a clip, written: the pedal is heard all the same.
    for length in [59_000, 60_000] {
        let long = Track::new(piano(), Style::Single, vec![note(60, 0, length)])
            .note_end(NoteEnd::Fade)
            .pedal(vec![(ms(0), ms(length))]);
        let long = session().plan(&long);
        assert_eq!(ids(&long.unwrap()), [true], "{length}");
    }
}

/// However soon after a short note its pitch is struck again, both sound.
#[test]
fn plays_a_short_note_before_its_repeat() {
    for (length, apart, sounds) in [(20, 40, 30), (20, 80, 60), (20, 100, 75), (20, 101, 51)] {
        let events = vec![note(60, 0, length), note(60, apart, length)];
        let track = Track::new(harpsichord(), Style::Melody, events);
        let plan = session().plan(&track.note_end(NoteEnd::Fade)).unwrap();
        let counts: Vec<_> = plan.placements().iter().map(|p| p.count / 48).collect();
        assert_eq!(counts, [sounds, 20], "{length} ms, {apart} ms apart");
    }
}

/// A new stroke on a key ends the note before it even where its pitch is
/// another and there is no time for a release.
#[test]
fn ends_a_key_struck_again_at_another_pitch() {
    let at = |cents, start| {
        let pitch = Pitch::Exact { key: 60, cents };
        Event::Note(TrackNote::new(pitch, ms(start), ms(300)))
    };
    for style in [Style::Melody, Style::Harmony(Lead::None)] {
        let track = Track::new(harpsichord(), style, vec![at(0.0, 0), at(20.0, 300)]);
        let plan = session().plan(&track.note_end(NoteEnd::Release)).unwrap();
        assert_eq!(
            sounds(&plan),
            [
                (0, 300, 80, false),
                (300, 300, 0, false),
                (600, 400, 0, true)
            ]
        );
    }
}

/// Where the track fades out, no release sounds past its end; a note held
/// into the longest clip's coda keeps its end.
#[test]
fn keeps_releases_within_the_track_and_the_longest_clip() {
    let track = Track::new(
        harpsichord(),
        Style::Melody,
        vec![note(60, 0, 1800), note(62, 1800, 5000)],
    )
    .note_end(NoteEnd::Release)
    .fade_out_at(ms(0));
    let plan = session().plan(&track).unwrap();
    assert_eq!(
        sounds(&plan),
        [
            (0, 1800, 0, false),
            (1800, 200, 10, true),
            (1800, 200, 80, false)
        ]
    );
    assert_eq!(plan.samples(), 96_000);
    for (held, releases) in [(59_900, 1), (59_950, 0)] {
        let track = Track::new(harpsichord(), Style::Single, vec![note(60, 0, held)]);
        let track = track.note_end(NoteEnd::Release);
        let plan = session().plan(&track).unwrap();
        assert_eq!(
            plan.placements().iter().filter(|p| p.release).count(),
            releases
        );
    }
}

/// A strum rings out by its release; one struck into it ends it, whatever
/// its notes.
#[test]
fn releases_a_strum_unless_the_next_follows() {
    let events = vec![
        Event::Chord(chord(&[60, 64, 67], 0, 500)),
        Event::Chord(chord(&[59, 62, 67], 500, 500)),
        Event::Chord(chord(&[60, 64, 67], 1200, 500)),
    ];
    let track = Track::new(guitar(), Style::Strums, events).note_end(NoteEnd::Release);
    let plan = session().plan(&track).unwrap();
    let releases: Vec<_> = plan
        .placements()
        .iter()
        .filter(|p| p.release)
        .map(|p| (p.at, p.count))
        .collect();
    assert_eq!(releases, [(48_000, 9_600), (81_600, 19_200)]);
}

/// The kinds of harp sound apart, so their clips are kept apart.
#[test]
fn tells_the_harps_apart() {
    let id = |kind| {
        let harp = Instrument::Harp(Harp::default().kind(kind));
        let track = Track::new(harp, Style::Melody, vec![note(60, 0, 500)]);
        session().plan(&track).unwrap().clips()[0]
            .id()
            .as_str()
            .to_owned()
    };
    let (concert, folk) = (id(HarpKind::Concert), id(HarpKind::Folk));
    assert!(concert.contains("-harp-"), "{concert}");
    assert!(folk.contains("-harp_folk-"), "{folk}");
}

/// Without a release clip of its own, a note fades out after its end over
/// its instrument's release where nothing follows on it, in less where the
/// next comes sooner; where the next follows on it as with a fade.
#[test]
fn lets_go_by_a_fade_after_the_end() {
    for (instrument, join, release) in [
        (Instrument::PlainTone(PlainTone::default()), 50, 20),
        (Instrument::Flute(Flute::default()), 50, 80),
        (Instrument::Clarinet(Clarinet::default()), 50, 60),
    ] {
        let events = vec![
            note(72, 0, 700),
            note(72, 700, 300),
            note(74, 1010, 690),
            note(74, 2000, 700),
        ];
        let track = Track::new(instrument.clone(), Style::Melody, events);
        let plan = session().plan(&track).unwrap();
        assert_eq!(plan.held(), 48 * 2700, "{instrument:?}");
        assert_eq!(plan.samples(), 48 * (2700 + release), "{instrument:?}");
        // The plain tone stops before a repeat.
        let stops = match instrument.kind() {
            InstrumentKind::PlainTone => 650,
            _ => 700,
        };
        assert_eq!(
            sounds(&plan),
            [
                (0, stops, join, false),
                (700, 310, join, false),
                (1010, 690 + release, release, false),
                (2000, 700 + release, release, false),
            ],
            "{instrument:?}"
        );
        let faded = session().plan(&track.note_end(NoteEnd::Fade)).unwrap();
        assert_eq!((faded.held(), faded.samples()), (48 * 2700, 48 * 2700));
        for style in [Style::Single, Style::Harmony(Lead::Highest)] {
            let track = Track::new(instrument.clone(), style, vec![note(72, 100, 500)]);
            let plan = session().plan(&track).unwrap();
            assert_eq!(sounds(&plan), [(100, 500 + release, release, false)]);
            assert_eq!(plan.held(), 48 * 600);
        }
    }
}

/// Mixed, a note let go goes on without a step: up to there it is the note
/// held on, and nowhere around it does the sound jump further from sample
/// to sample than the held note itself does, or the jacks' noise. By chance
/// that noise is now and then stronger there than later, so the median of
/// several seeds counts: a step would show with each.
#[test]
fn lets_go_without_a_click() {
    for (key, length) in [
        (36, 40),
        (36, 700),
        (60, 15),
        (60, 150),
        (60, 3000),
        (84, 100),
        (84, 900),
    ] {
        let mut shares = [0, 1, 2, 3, 4].map(|seed| bend_let_go(key, length, seed));
        shares.sort_by(f32::total_cmp);
        assert!(shares[2] <= 1.0, "{key} {length}: {shares:?}");
    }
}

/// The sharpest bend where a harpsichord's note is let go, as a share of
/// what the note held on and the jacks' noise allow.
fn bend_let_go(key: u8, length: i64, seed: u64) -> f32 {
    let single =
        |length| Track::new(harpsichord(), Style::Single, vec![note(key, 0, length)]).seed(seed);
    let (plan, out) = mixed(&single(length).note_end(NoteEnd::Release));
    let at = plan.placements()[1].at as usize;
    let (_, held) = mixed(&single(length + 200).note_end(NoteEnd::Fade));
    assert!(out[..at] == held[..at], "{key} {length}");
    // The second difference shows a step or a corner.
    let bend = |s: &[f32], i: usize| (s[i + 1] - 2.0 * s[i] + s[i - 1]).abs();
    let around = at - 480..at + 480;
    let most =
        |s: &[f32], range: std::ops::Range<usize>| range.map(|i| bend(s, i)).fold(0.0, f32::max);
    // The jacks' noise once it has risen.
    let noise = most(&out, at + 480..at + 1440);
    most(&out, around.clone()) / (1.3 * most(&held, around).max(noise))
}

fn sung(key: u8, start: i64, length: i64) -> TrackNote {
    TrackNote::new(Pitch::Key(key), ms(start), ms(length))
}

/// The ends of a singer's compass are sung at any A4.
#[test]
fn plans_the_compass_at_any_a4() {
    for a4 in [220.0, 390.0, 415.0, 480.0, 880.0] {
        for singer in [Singer::male(), Singer::female()] {
            let compass = singer.compass();
            let notes = [
                sung(*compass.start(), 0, 200),
                sung(*compass.end(), 200, 200),
            ];
            let track = Track::new(
                Instrument::Voice(Voice::new(singer)),
                Style::Melody,
                notes.map(Event::Note).to_vec(),
            );
            assert!(session().a4(a4).plan(&track).is_ok(), "{a4}");
        }
    }
}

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
        let starts: Vec<u64> = plan.placements().iter().map(|p| p.at).collect();
        assert_eq!(starts, [0, 24_000, 27_840, 48_000, 62_400]);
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
    assert_eq!((p.at, p.count, p.fade_out), (48_000, 42_240, 0));
    assert_eq!((p.gain, p.level), (from_db(-3.0), from_db(-6.0)));
    let [glide] = p.glides[..] else {
        panic!("one glide")
    };
    assert_eq!((glide.at, glide.over, glide.to), (18_240, 3_840, 1.0));
    let plan = session().plan(&track.fade_out_at(ms(-1))).unwrap();
    assert_eq!((plan.held(), plan.samples()), (86_400, 90_240));
    let voice = Instrument::Voice(Voice::new(Singer::male()));
    for style in [Style::Melody, Style::Single] {
        let track = Track::new(voice.clone(), style.clone(), vec![note(57, 1900, 400)]);
        let plan = session().plan(&track.fade_out_at(ms(0))).unwrap();
        assert_eq!(plan.samples(), 96_000);
        let far = vec![Event::Note(TrackNote::new(
            Pitch::Key(57),
            Micros(i64::MAX - 1),
            ms(400),
        ))];
        let track = Track::new(voice.clone(), style, far);
        assert_eq!(session().plan(&track).unwrap().placements().len(), 1);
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

/// Each option of a voice, each phone and each length has an id of its
/// own.
#[test]
fn ids_voices_apart() {
    let he = Singer::male();
    let of = |singer: Singer| Voice::new(singer);
    let own = |f3: Option<f64>| {
        let vowel = VowelFormants::new(400.0, 1800.0);
        Vowel::Formants(f3.map_or(vowel, |hz| vowel.f3(hz)))
    };
    let voices = [
        of(he.clone()),
        of(Singer::female()),
        of(he.clone().formant_scale(1.1)),
        of(he.clone().f2_scale(1.1)),
        of(he.clone().tilt_db(1.1)),
        of(he.clone().persona(1)),
        of(he.clone().breath(1.1)),
        of(he.clone().vibrato_rate(5.0)),
        of(he.clone().vibrato_depth(80.0)),
        of(he.clone().attack(ms(80))),
        of(he.clone()).vibrato(0.5),
        of(he.clone()).vowel_set(VowelSet::Classical),
        of(he.clone()).blend(VoiceBlend::Lead),
        of(he.clone()).blend(VoiceBlend::Among),
        of(he.clone()).approach_for(ms(0)),
        of(he.clone()).__high_band(true),
        of(he.clone()).phone(Phone::Hum),
        of(he.clone()).phone(Vowel::E),
        of(he.clone()).phone(own(None)),
        of(he.clone()).phone(own(Some(2600.0))),
    ];
    let mut ids = std::collections::BTreeSet::new();
    let mut count = 0;
    let mut add = |voice: &Voice, note: TrackNote, style, seed| {
        let track = Track::new(
            Instrument::Voice(voice.clone()),
            style,
            vec![Event::Note(note)],
        );
        let plan = session().plan(&track.seed(seed)).unwrap();
        let id = plan.clips()[0].id().as_str().to_owned();
        let allowed = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        assert!(id.chars().all(allowed), "{id}");
        assert!(ids.insert(id.clone()), "{id}");
        count += 1;
    };
    for voice in &voices {
        for style in [Style::Single, Style::Melody] {
            add(voice, sung(60, 0, 300), style, 0);
        }
    }
    let voice = &voices[0];
    add(voice, sung(60, 0, 301), Style::Single, 0);
    add(voice, sung(60, 0, 301), Style::Melody, 0);
    add(voice, sung(60, 0, 300), Style::Melody, 1);
    add(voice, sung(60, 0, 300).phone(Vowel::O), Style::Melody, 0);
    assert_eq!(ids.len(), count);
    let id = |note| {
        let events = vec![Event::Note(note)];
        let track = Track::new(Instrument::Voice(voice.clone()), Style::Melody, events);
        session().plan(&track).unwrap().clips()[0]
            .id()
            .as_str()
            .to_owned()
    };
    assert_eq!(id(sung(69, 0, 300).phone(Vowel::A)), id(sung(69, 0, 300)));
    assert_eq!(
        id(sung(69, 0, 300)),
        "k1-voice_male_ap300000_pa-r9-48000-line-407b800000000000_380000-s0"
    );
}

#[test]
fn refuses_what_a_voice_cannot_sing() {
    let voice = Voice::new(Singer::female());
    let hums = voice.clone().phone(Phone::Hum);
    let odd = Vowel::Formants(VowelFormants::new(900.0, 400.0));
    let unsupported = |what| Error::Unsupported {
        instrument: InstrumentKind::Voice,
        what,
    };
    let first = sung(60, 0, 100);
    let then = |note: TrackNote| vec![first.clone(), note];
    let melody = Style::Melody;
    let long: Vec<TrackNote> = (0..4)
        .map(|i| sung(60 + i, i64::from(i) * 16_000, 16_000))
        .collect();
    let cases = [
        (
            Voice::new(Singer::male().breath(4.0)),
            melody.clone(),
            vec![],
            Error::InvalidSinger { field: "breath" },
        ),
        (
            voice.clone().phone(odd),
            Style::Single,
            then(first.clone()),
            Error::InvalidVowel { at: None },
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 100, 100).phone(odd)),
            Error::InvalidVowel { at: Some(1) },
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 100, 100).phone(Phone::Hum)),
            unsupported(Capability::Phone),
        ),
        (
            hums.clone(),
            melody.clone(),
            then(sung(62, 100, 100).phone(Vowel::A)),
            unsupported(Capability::Phone),
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 100, 100).join(Join::Slur)),
            unsupported(Capability::Slur),
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(127, 100, 100)),
            Error::InvalidPitch {
                hz: crate::plan::tuning::key_hz(127, 0.0, 440.0),
                at: Some(1),
            },
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 50, 100)),
            Error::InvalidEvent { at: 1 },
        ),
        (
            voice,
            melody.clone(),
            long,
            Error::InvalidLength {
                length: ms(64_000),
                at: Some(0),
            },
        ),
    ];
    for (voice, style, notes, error) in cases {
        let events = notes.into_iter().map(Event::Note).collect();
        let track = Track::new(Instrument::Voice(voice), style, events);
        assert_eq!(session().plan(&track), Err(error), "{track:?}");
    }
    let events = vec![Event::Note(first.clone().phone(Phone::Hum))];
    let track = Track::new(Instrument::Voice(hums), melody.clone(), events);
    assert!(session().plan(&track).is_ok());
    let events = vec![Event::Note(first.phone(Vowel::A))];
    let error = Error::Unsupported {
        instrument: InstrumentKind::Piano,
        what: Capability::Phone,
    };
    assert_eq!(
        session().plan(&Track::new(piano(), melody, events)),
        Err(error)
    );
}

fn claves() -> Instrument {
    Instrument::Claves(Claves::default())
}

fn hit(start: i64) -> TrackHit {
    TrackHit::new(ms(start))
}

/// Hits 100 ms apart ring over each other, each whole and as level 1's, at
/// its gain and the track's.
#[test]
fn places_hits_whole() {
    let accented = hit(100).strength(Strength::Accented).gain_db(-6.0);
    let events = vec![
        Event::Hit(hit(200)),
        Event::Hit(hit(0)),
        Event::Hit(accented),
    ];
    let track = Track::new(claves(), Style::Hits, events)
        .seed(3)
        .gain_db(-3.0);
    let (plan, out) = mixed(&track);
    let ids: Vec<_> = plan.clips().iter().map(|c| c.id().as_str()).collect();
    assert_eq!(
        ids,
        ["k1-claves-r1-48000-hit-s3", "k1-claves-r1-48000-hit-acc-s3"]
    );
    let placed: Vec<_> = plan
        .placements()
        .iter()
        .map(|p| (p.clip, p.at, p.count, p.fade_out))
        .collect();
    assert_eq!(
        placed,
        [
            (0, 0, 12_000, 0),
            (1, 4_800, 12_000, 0),
            (0, 9_600, 12_000, 0)
        ]
    );
    let mut sum = vec![0.0f64; 21_600];
    for (at, strength, gain) in [
        (0, Strength::Plain, 1.0),
        (4_800, Strength::Accented, from_db(-6.0)),
        (9_600, Strength::Plain, 1.0),
    ] {
        let alone = Hit::new(claves()).strength(strength).seed(3);
        let alone = Renderer::new(48_000)
            .unwrap()
            .render(&Sound::Hit(alone))
            .unwrap();
        for (out, x) in sum[at..].iter_mut().zip(alone.samples) {
            *out += f64::from(x) * (gain * from_db(-3.0));
        }
    }
    assert_eq!(out.len(), sum.len());
    assert!(
        out.iter()
            .zip(&sum)
            .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-6)
    );
}

/// Each hit of the claves with a seed of its own is a clip of its own,
/// the metronome's are one; the track's fade-out cuts the last.
#[test]
fn varies_and_cuts_hits() {
    let clips = |instrument: Instrument| {
        let events = (0..4).map(|i| Event::Hit(hit(i * 500))).collect();
        let track = Track::new(instrument, Style::Hits, events).variation(Variation::PerSound);
        session().plan(&track).unwrap().clips().len()
    };
    assert_eq!(clips(claves()), 4);
    assert_eq!(clips(Instrument::Metronome(Metronome::default())), 1);
    let events = [1_900, 2_000].map(|at| Event::Hit(hit(at))).to_vec();
    let track = Track::new(claves(), Style::Hits, events).fade_out_at(ms(0));
    let plan = session().plan(&track).unwrap();
    let [last] = plan.placements() else {
        panic!("one hit before the end")
    };
    assert_eq!((last.at, last.count), (91_200, 4_800));
    assert_eq!(plan.clips()[0].samples(), 12_000);
}

#[test]
fn takes_hits_in_their_style_alone() {
    let refused = |instrument: Instrument, style: Style, event: Event| {
        session()
            .plan(&Track::new(instrument, style, vec![event]))
            .unwrap_err()
    };
    let struck = || Event::Hit(hit(0));
    for style in [
        Style::Single,
        Style::Melody,
        Style::Harmony(Lead::Highest),
        Style::Strums,
    ] {
        assert_eq!(
            refused(guitar(), style, struck()),
            Error::InvalidEvent { at: 0 }
        );
    }
    for event in [note(60, 0, 100), Event::Chord(chord(&[60], 0, 100))] {
        assert_eq!(
            refused(claves(), Style::Hits, event),
            Error::InvalidEvent { at: 0 }
        );
    }
    assert_eq!(
        refused(piano(), Style::Hits, struck()),
        Error::Unsupported {
            instrument: InstrumentKind::Piano,
            what: Capability::Hit
        }
    );
    assert_eq!(
        refused(claves(), Style::Hits, Event::Hit(hit(-1))),
        Error::InvalidStart {
            start: ms(-1),
            at: 0
        }
    );
    assert_eq!(
        refused(claves(), Style::Hits, Event::Hit(hit(0).gain_db(49.0))),
        Error::InvalidGain {
            gain_db: 49.0,
            at: Some(0)
        }
    );
}

#[test]
fn ids_an_emphasis_only_where_there_is_one() {
    let hz = vec![220.0, 440.0];
    let id = |sound| Clip::new(sound, 48_000).id().as_str().to_owned();
    let note = |emphasis| Note::new(guitar(), 440.0, ms(500)).emphasis(emphasis);
    let plain = "k1-guitar_flat_top-r8-48000-n-407b800000000000-s0";
    assert_eq!(id(Sound::Note(note(0.0))), plain);
    assert_eq!(id(Sound::Note(note(-0.0))), plain);
    assert_eq!(
        id(Sound::Note(note(0.5))),
        "k1-guitar_flat_top-r8-48000-n-407b800000000000-e3fe0000000000000-s0"
    );
    let chord = |emphasis| {
        let chord = Chord::new(guitar(), hz.clone(), ms(500));
        id(Sound::Chord(chord.emphasis(emphasis)))
    };
    assert_eq!(chord(vec![0.0, -0.0]), chord(vec![]));
    assert!(chord(vec![0.0, 0.5]).contains("-e0000000000000000_3fe0000000000000-"));
    let release = |emphasis| {
        let note = Note::new(piano(), 440.0, ms(500)).emphasis(emphasis);
        id(Sound::Release(note))
    };
    assert_eq!(release(-0.0), release(0.0));
    assert!(release(0.5).contains("-e3fe0000000000000-"));
}

#[test]
fn refuses_an_emphasis_at_its_event() {
    let refused = |instrument, style, event| {
        let track = Track::new(instrument, style, vec![note(60, 0, 100), event]);
        session().plan(&track).unwrap_err()
    };
    let single = |event| {
        let track = Track::new(guitar(), Style::Single, vec![event]);
        session().plan(&track).unwrap_err()
    };
    let unsupported = |instrument| Error::Unsupported {
        instrument,
        what: Capability::Emphasis,
    };
    let bad = |emphasis: Vec<f64>| Event::Chord(chord(&[60, 64], 400, 100).emphasis(emphasis));
    let played =
        |emphasis| Event::Note(TrackNote::new(Pitch::Key(60), ms(100), ms(100)).emphasis(emphasis));
    // Out of range or not one per note, before what is not supported.
    for emphasis in [vec![0.5, 1.5], vec![0.5], vec![0.0, f64::NAN]] {
        for style in [Style::Strums, Style::Harmony(Lead::None)] {
            assert_eq!(
                refused(guitar(), style, bad(emphasis.clone())),
                Error::InvalidEmphasis { at: Some(1) }
            );
        }
        assert_eq!(
            single(bad(emphasis)),
            Error::InvalidEmphasis { at: Some(0) }
        );
    }
    for style in [Style::Melody, Style::Strums, Style::Harmony(Lead::Highest)] {
        assert_eq!(
            refused(guitar(), style.clone(), played(-2.0)),
            Error::InvalidEmphasis { at: Some(1) }
        );
        assert_eq!(
            refused(Instrument::Harp(Harp::default()), style, played(1.0)),
            unsupported(InstrumentKind::Harp)
        );
    }
    assert_eq!(
        refused(
            Instrument::Harp(Harp::default()),
            Style::Harmony(Lead::None),
            bad(vec![0.5, 0.0])
        ),
        unsupported(InstrumentKind::Harp)
    );
    // A chord struck as notes, on an instrument without level-1 chords.
    let track = |emphasis| {
        let flute = Instrument::Flute(Flute::default());
        session().plan(&Track::new(flute, Style::Single, vec![bad(emphasis)]))
    };
    assert_eq!(
        track(vec![0.5, 2.0]),
        Err(Error::InvalidEmphasis { at: Some(0) })
    );
    assert_eq!(
        track(vec![0.5, 0.0]),
        Err(unsupported(InstrumentKind::Flute))
    );
    assert_eq!(track(vec![0.0, 0.0]), track(vec![]));
}
