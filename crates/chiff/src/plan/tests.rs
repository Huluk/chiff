use crate::instrument::harpsichord;
use crate::plan::rules::{MIN_CLIP, coda};
use crate::plan::{Clip, Placement, Plan, Skip};
use crate::signal::from_db;
use crate::time::samples_for;
use crate::{
    Accent, Capability, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, DataSet, Direction,
    Error, Event, Flute, FluteKind, FluteSound, Guitar, Harp, HarpKind, Harpsichord, Hit,
    Instrument, InstrumentKind, Join, Lead, Metronome, Micros, Note, NoteEnd, Onset, Organ,
    OrganTouch, Phone, Piano, PianoPedal, Pitch, PlainTone, Renderer, Session, Singer, Sound,
    Spread, Strength, Style, Track, TrackChord, TrackHit, TrackNote, Tuning, TuningTable,
    Variation, Voice, VoiceBlend, Vowel, VowelFormants, VowelSet,
};

mod accents;
mod attack_points;
mod cello;
mod chords;
mod clips;
mod hits;
mod in_step;
mod palm;
mod refusals;
mod releases;
mod slurs;
mod voice;
mod wind;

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

/// One that plans notes as though heard as they begin: how they are joined,
/// without how much sooner each starts.
fn at_once() -> Session {
    session().__heard_at_once()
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
    let plan = at_once().plan(&track).unwrap();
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
    let rendered = at_once().renderer().render_clip(clip).unwrap();
    let alone = Renderer::new(48_000)
        .unwrap()
        .render(&Sound::Note(Note::new(piano(), 440.0, ms(1100)).seed(5)))
        .unwrap();
    assert_eq!(rendered.held, rendered.samples.len());
    // Up to its coda the clip is the note held on.
    assert_eq!(rendered.samples[..48_000], alone.samples[..48_000]);
    let empty = at_once()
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
fn fades_the_part_out() {
    let track = Track::new(
        guitar(),
        Style::Strums,
        vec![note(60, 0, 3000), note(62, 2500, 500), note(64, 2600, 100)],
    )
    .fade_out_at(ms(500));
    let plan = at_once().plan(&track).unwrap();
    let fade = plan.fade_out().unwrap();
    assert_eq!((fade.from, fade.over), (24_000, 96_000));
    let counts: Vec<_> = plan.placements().iter().map(|p| (p.at, p.count)).collect();
    assert_eq!(counts, [(0, 120_000)]);
    assert_eq!(plan.clips().len(), 1);
    assert_eq!(plan.samples(), 120_000);
    let cut = Track::new(guitar(), Style::Strums, vec![note(60, 0, 20_000)]).fade_out_at(ms(0));
    let plan = at_once().plan(&cut).unwrap();
    assert_eq!(
        (plan.placements()[0].count, plan.clips()[0].samples()),
        (96_000, samples_for(ms(2200), 48_000) as usize)
    );
    let tone = Instrument::PlainTone(PlainTone::default());
    let long = Track::new(tone, Style::Melody, vec![note(69, 0, 5000)]).fade_out_at(ms(0));
    let plan = at_once().plan(&long).unwrap();
    assert_eq!(
        (plan.placements()[0].count, plan.clips()[0].samples()),
        (96_000, samples_for(ms(2020), 48_000) as usize)
    );
    // A tongued note cut before it would go on is its start alone.
    let flute = Instrument::Flute(Flute::default());
    let events = vec![note(72, 0, 2000), note(74, 2000, 1000)];
    let cut = Track::new(flute, Style::Melody, events).fade_out_at(ms(400));
    let plan = at_once().plan(&cut).unwrap();
    let ids: Vec<_> = plan.clips().iter().map(|l| l.id().as_str()).collect();
    assert_eq!((ids.len(), plan.placements().len()), (2, 2), "{ids:?}");
    assert!(ids[1].ends_with("-start-s0"));
    let before = Track::new(guitar(), Style::Strums, vec![note(60, 0, 100)]).fade_out_at(ms(-5));
    assert_eq!(at_once().plan(&before).unwrap().fade_out().unwrap().from, 0);
}

#[test]
fn fades_by_the_instrument_up_to_the_longest_clip() {
    let placed = |instrument, held| {
        let track = Track::new(instrument, Style::Single, vec![note(69, 0, held)]);
        let plan = at_once().plan(&track.note_end(NoteEnd::Fade)).unwrap();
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
    let plan = at_once().plan(&melody).unwrap();
    let p = plan.placements().last().unwrap();
    assert_eq!((p.count, p.fade_out), (plan.clips()[p.clip].samples(), 0));
}

/// The latest start of a note.
const LATEST: i64 = i64::MAX - crate::plan::rules::LEAD.0;

#[test]
fn plans_starts_far_out_in_order() {
    let far = |start| Event::Note(TrackNote::new(Pitch::Key(62), Micros(start), ms(1000)));
    let sample = |start: i64, rate: u32| (i128::from(start) * i128::from(rate) / 1_000_000) as u64;
    let track = Track::new(
        guitar(),
        Style::Strums,
        vec![note(60, 1000, 100), far(LATEST)],
    )
    .note_end(NoteEnd::Fade);
    let ats: Vec<_> = at_once()
        .plan(&track)
        .unwrap()
        .placements()
        .iter()
        .map(|p| p.at)
        .collect();
    assert_eq!(ats, [48_000, sample(LATEST, 48_000)]);
    let fast = Session::new(192_000).unwrap().__heard_at_once();
    let track = Track::new(piano(), Style::Single, vec![far(48_038_396_025_000)]);
    assert_eq!(fast.plan(&track).unwrap().placements()[0].count, 192_000);
    let faded = Track::new(piano(), Style::Single, vec![]).fade_out_at(Micros(LATEST));
    let fade = fast.plan(&faded).unwrap().fade_out().unwrap();
    assert_eq!(fade.from, sample(LATEST, 192_000));
    let melody = |instrument, starts: &[i64]| {
        let events = starts.iter().map(|&start| far(start)).collect();
        Track::new(instrument, Style::Melody, events).note_end(NoteEnd::Fade)
    };
    let starts = [LATEST - 1_300_000, LATEST - 50_000];
    let keyed = |key, start| Event::Note(TrackNote::new(Pitch::Key(key), Micros(start), ms(1000)));
    let events = vec![keyed(60, starts[0]), keyed(62, starts[1])];
    let piano_melody = at_once()
        .plan(&Track::new(piano(), Style::Melody, events).note_end(NoteEnd::Fade))
        .unwrap();
    let counts: Vec<_> = piano_melody.placements().iter().map(|p| p.count).collect();
    let held = |from: i64| (sample(LATEST, 48_000) - sample(from, 48_000)) as usize;
    assert_eq!(counts, starts.map(held));
    assert_eq!(
        at_once().plan(&melody(piano(), &[LATEST, LATEST])).err(),
        Some(Error::InvalidEvent { at: 1 })
    );
    // Later there is no time left to start sooner in.
    let start = Micros(LATEST + 1);
    let late = Track::new(piano(), Style::Single, vec![far(start.0)]);
    let refused = Some(Error::InvalidStart { start, at: 0 });
    assert_eq!(at_once().plan(&late).err(), refused);
    let flute = || Instrument::Flute(Flute::default());
    let shifted = |rate: u32, start: i64| {
        let session = Session::new(rate).unwrap().__heard_at_once();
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
        let plan = at_once().plan(&Track {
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
    let end = at_once().plan(&melody(flute(), &[LATEST])).unwrap();
    assert!(end.placements().iter().all(|p| p.count == 0));
}

#[test]
fn gives_the_placements_of_a_stretch() {
    let track = Track::new(
        guitar(),
        Style::Strums,
        vec![
            note(60, 0, 2000),
            note(55, 500, 100),
            note(64, 1000, 100),
            note(65, 3000, 100),
        ],
    )
    .note_end(NoteEnd::Fade);
    let plan = at_once().plan(&track).unwrap();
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
        Some(Sound::Note(note)) => note.hz,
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

fn claves() -> Instrument {
    Instrument::Claves(Claves::default())
}

fn hit(start: i64) -> TrackHit {
    TrackHit::new(ms(start))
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
