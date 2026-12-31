//! Lines of the flute and the clarinet.

use super::*;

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
            at_once().plan(&track.note_end(NoteEnd::Fade)).unwrap()
        };
        let (auto, joined) = (plan(Join::Auto), plan(Join::Onset(tongued)));
        let tongued_id = format!("-t{:016x}-s0", 0.5f64.to_bits());
        assert_eq!(
            joined.clips()[0].id().as_str(),
            auto.clips()[0].id().as_str().replace("-s0", &tongued_id)
        );
        let hz = crate::plan::tuning::key_hz(72, 0.0, 440.0);
        let alone = Note::new(instrument.clone(), hz, ms(880)).onset(tongued);
        let mut renderer = at_once().renderer();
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
    // the piano 60 ms into the next and through a rest up to
    // it; before a repeat 50 ms early, or a quarter of the time between
    // two starts close together; on the plain tone where it ends before
    // a rest.
    let strings = [560, 950, 1760, 2050, 2360, 2360, 2455, 2540, 2660];
    // A harp's rings into its repeat as into any other note.
    let harp = [560, 1060, 1760, 2160, 2360, 2440, 2540, 2620, 2660];
    let cases = [
        (piano(), strings, 80),
        (Instrument::Harp(Harp::default()), harp, 80),
        (
            Instrument::PlainTone(PlainTone::default()),
            [500, 950, 1500, 2000, 2300, 2360, 2455, 2540, 2660],
            50,
        ),
    ];
    for (instrument, stops, release) in cases {
        let empty = Track::new(instrument.clone(), Style::Melody, vec![]);
        let plan = at_once().plan(&empty).unwrap();
        assert_eq!((plan.clips().len(), plan.placements().len()), (0, 0));
        let track = Track::new(instrument.clone(), Style::Melody, events.clone())
            .gain_db(-6.0)
            .note_end(NoteEnd::Fade);
        let plan = at_once().plan(&track).unwrap();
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
        let faded = at_once().plan(&track.fade_out_at(ms(0))).unwrap();
        let counts: Vec<_> = faded.placements().iter().map(|p| p.count).collect();
        assert_eq!(
            counts[..3],
            placed.iter().map(|p| p.1).collect::<Vec<_>>()[..3]
        );
        assert_eq!(counts[3..], [48 * 300]);
    }
}

/// Each note of a melody has its own emphasis, slurred, tongued and going on
/// alike; notes of one pitch share a clip only where they share it.
#[test]
fn plays_each_note_of_a_wind_melody_at_its_emphasis() {
    for wind in [
        Instrument::Clarinet(Clarinet::default()),
        Instrument::Flute(Flute::default()),
    ] {
        let melody = |emphases: [f64; 4]| {
            // Tongued and going on, a slur, and the first pitch again.
            let notes = [
                (72, 0, 900),
                (74, 900, 100),
                (76, 1000, 100),
                (72, 1100, 900),
            ];
            let events = notes
                .iter()
                .zip(emphases)
                .map(|(&(key, start, length), emphasis)| {
                    Event::Note(
                        TrackNote::new(Pitch::Key(key), ms(start), ms(length)).emphasis(emphasis),
                    )
                });
            Track::new(wind.clone(), Style::Melody, events.collect())
        };
        let ids = |emphases| -> Vec<String> {
            let plan = session().plan(&melody(emphases)).unwrap();
            let ids = plan
                .clips()
                .iter()
                .map(|clip| clip.id().as_str().to_owned());
            ids.collect()
        };
        let plain = ids([0.0; 4]);
        assert_eq!(ids([0.0, -0.0, -0.0, 0.0]), plain);
        assert!(plain.iter().all(|id| !id.contains("-e")), "{plain:?}");
        let strong = ids([1.0; 4]);
        assert_eq!(strong.len(), plain.len());
        assert!(strong.iter().all(|id| id.contains("-e3ff0")), "{strong:?}");
        let apart = ids([1.0, 0.0, 0.0, -1.0]);
        assert!(apart.len() > plain.len(), "{apart:?}");
        assert!(apart.iter().any(|id| id.contains("-ebff0")), "{apart:?}");
    }
}
