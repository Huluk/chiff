use std::sync::Arc;

use super::*;
use crate::fixtures::{double, fields, int, sound_miss};
use crate::plan::mix::span;
use crate::{
    Clarinet, Claves, Event, Flute, Harp, Instrument, Micros, Pitch, Plan, Session, Strength,
    Style, Track, TrackHit, TrackNote,
};

const TIMELINE: &str = include_str!("../../fixtures/timeline.txt");

const RATE: u32 = 48_000;

/// A triangle wave of `period` samples at `base`, at another level over
/// each of `spans`, as Tontreffer's tests of its level rule make it.
fn wave(length: usize, period: usize, base: f64, spans: &[(usize, usize, f64)]) -> Arc<[f32]> {
    (0..length)
        .map(|j| {
            let level = spans
                .iter()
                .rfind(|(from, to, _)| (*from..*to).contains(&j))
                .map_or(base, |span| span.2);
            (level * (1.0 - 4.0 * ((j % period) as f64 / period as f64 - 0.5).abs())) as f32
        })
        .collect()
}

fn whole(timeline: &Timeline) -> Vec<f32> {
    let mut out = vec![1.0; timeline.samples() as usize];
    assert_eq!(timeline.mixer().fill(&mut out), out.len());
    out
}

fn peak(samples: &[f32]) -> f64 {
    crate::signal::peak_of(samples)
}

fn bits(samples: &[f32]) -> Vec<u32> {
    samples.iter().map(|s| s.to_bits()).collect()
}

/// The fingerprints of Tontreffer's `level_rule_test.dart`.
#[test]
fn holds_the_peak_as_the_reference_rule() {
    let cases = [
        (
            wave(24_000, 109, 0.5, &[(12_010, 12_150, 1.2)]),
            3_438_581_868,
        ),
        (
            wave(24_000, 109, 0.5, &[(6000, 6100, 1.0), (9000, 9050, 1.6)]),
            3_728_033_597,
        ),
        (
            wave(20_017, 7, 0.6, &[(20_000, 20_017, 1.1)]),
            2_861_323_817,
        ),
        (
            wave(48_000, 97, 2.0, &[(0, 16_000, 1.05), (16_000, 32_000, 1.4)]),
            1_497_948_268,
        ),
    ];
    for (i, (samples, fingerprint)) in cases.into_iter().enumerate() {
        let mut timeline = Timeline::new(RATE).unwrap();
        timeline.add(Part::audio(samples, RATE).unwrap()).unwrap();
        let held = whole(&timeline);
        let hash = held.iter().fold(0x811c_9dc5_u32, |hash, s| {
            (hash ^ s.to_bits()).wrapping_mul(0x0100_0193)
        });
        assert_eq!(hash, fingerprint, "case {i}");
        assert!(peak(&held) <= 0.89, "case {i}");
    }
}

#[test]
fn sums_and_holds_as_the_reference_mix() {
    let mut cases = 0;
    let mut lines = fields(TIMELINE).peekable();
    while let Some(case) = lines.next() {
        assert_eq!(case[0], "case");
        let rate = int(case[2]) as u32;
        let mut timeline = Timeline::new(rate).unwrap();
        while let Some(p) = lines.next_if(|line| line[0] == "part") {
            let samples = wave(int(p[3]) as usize, int(p[4]) as usize, double(p[5]), &[]);
            let part = Part::audio(samples, rate)
                .unwrap()
                .at(Micros(int(p[1])))
                .gain_db(double(p[2]));
            timeline.add(part).unwrap();
        }
        let held = lines.next().unwrap();
        assert_eq!(held[0], "held");
        let miss = sound_miss(&whole(&timeline), held[1], &held[2..]);
        assert_eq!(miss, None, "{}", case[1]);
        cases += 1;
    }
    assert_eq!(cases, 4);
}

/// A flute melody that slurs and goes on, a clarinet's, a harp cut by its
/// track's fade, and claves.
fn plans(session: &Session) -> Vec<Plan> {
    let note = |key, start, length| {
        let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
        Event::Note(TrackNote::new(Pitch::Key(key), start, length))
    };
    let melody = vec![
        note(74, 0, 400),
        note(72, 400, 90),
        note(76, 490, 700),
        note(76, 1190, 650),
    ];
    let hits = [0, 300, 600]
        .map(|at| Event::Hit(TrackHit::new(Micros::from_millis(at)).strength(Strength::Accented)));
    let strums = vec![note(48, 0, 900), note(55, 200, 900), note(60, 400, 1500)];
    let tracks = [
        Track::new(
            Instrument::Flute(Flute::default()),
            Style::Melody,
            melody.clone(),
        ),
        Track::new(
            Instrument::Clarinet(Clarinet::default()),
            Style::Melody,
            melody,
        ),
        Track::new(Instrument::Harp(Harp::default()), Style::Strums, strums)
            .fade_out_at(Micros::from_millis(1200)),
        Track::new(
            Instrument::Claves(Claves::default()),
            Style::Hits,
            hits.to_vec(),
        ),
    ];
    session.plan_all(&tracks).unwrap()
}

fn rendered(session: &Session, plan: &Plan) -> Vec<Arc<[f32]>> {
    let mut renderer = session.renderer();
    plan.clips()
        .iter()
        .map(|clip| renderer.render_clip(clip).unwrap().samples.into())
        .collect()
}

/// The plans together, too loud where they meet.
fn piece() -> Timeline {
    let session = Session::new(RATE).unwrap();
    let mut timeline = Timeline::new(RATE).unwrap();
    for (i, plan) in plans(&session).into_iter().enumerate() {
        let mut clips = rendered(&session, &plan).into_iter();
        let part = Part::plan(plan, |_| clips.next()).unwrap();
        let start = Micros(i as i64 * 12_345);
        timeline.add(part.at(start).gain_db(6.0)).unwrap();
    }
    timeline
}

#[test]
fn mixes_a_plan_by_its_formula() {
    let session = Session::new(RATE).unwrap();
    let plans = plans(&session);
    assert!(plans[0].placements().iter().any(|p| p.goes_on.is_some()));
    assert!(plans[2].fade_out().is_some());
    for plan in plans {
        let clips = rendered(&session, &plan);
        let slices: Vec<&[f32]> = clips.iter().map(|clip| &**clip).collect();
        let want = span(
            plan.placements(),
            plan.fade_out(),
            &slices,
            0,
            plan.samples(),
        );
        let mut asked = clips.iter().cloned();
        let ids: Vec<_> = plan.clips().iter().map(|clip| clip.id().clone()).collect();
        let mut seen = Vec::new();
        let part = Part::plan(plan, |clip| {
            seen.push(clip.id().clone());
            asked.next()
        });
        assert_eq!(seen, ids);
        let mut timeline = Timeline::new(RATE).unwrap().unlimited();
        timeline.add(part.unwrap()).unwrap();
        assert_eq!(bits(&whole(&timeline)), bits(&want));
    }
}

#[test]
fn gives_the_same_in_any_blocks_from_any_start() {
    let limited = piece();
    let free = limited.clone().unlimited();
    let (held, sum) = (whole(&limited), whole(&free));
    assert!(peak(&sum) > 0.89 && peak(&held) <= 0.89);
    assert!(held.iter().zip(&sum).any(|(a, b)| a == b && *a != 0.0));
    for (timeline, want) in [(&limited, &held), (&free, &sum)] {
        for size in [1, 47, 48, 512, 4801] {
            let mut mixer = timeline.mixer();
            let mut out = Vec::new();
            let mut block = vec![0.0; size];
            loop {
                let count = mixer.fill(&mut block);
                if count == 0 {
                    break;
                }
                out.extend_from_slice(&block[..count]);
                assert_eq!(mixer.position(), out.len() as u64);
            }
            assert_eq!(bits(&out), bits(want), "blocks of {size}");
        }
        let mut mixer = timeline.mixer();
        for start in [50_000, 10, 50_000, 9_647, 9_648, 9_700, 70_001, 0] {
            mixer.seek(start as u64);
            let mut block = vec![0.0; 3000];
            mixer.fill(&mut block[..1000]);
            mixer.fill(&mut block[1000..]);
            assert_eq!(bits(&block), bits(&want[start..][..3000]), "from {start}");
        }
    }
}

#[test]
fn is_silent_past_its_end() {
    let mut timeline = Timeline::new(RATE).unwrap();
    assert_eq!(timeline.samples(), 0);
    let mut out = [1.0; 8];
    assert_eq!(timeline.mixer().fill(&mut out), 0);
    assert_eq!(out, [0.0; 8]);

    let empty = Part::audio([], RATE).unwrap().at(Micros(5_000_000));
    timeline.add(empty).unwrap();
    assert_eq!(timeline.samples(), 0);

    timeline.add(Part::audio([0.5; 5], RATE).unwrap()).unwrap();
    let mut mixer = timeline.mixer();
    out = [1.0; 8];
    assert_eq!(mixer.fill(&mut out), 5);
    assert_eq!(out, [0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0]);
    assert_eq!((mixer.fill(&mut out), mixer.position()), (0, 5));
    mixer.seek(u64::MAX);
    assert_eq!((mixer.fill(&mut out), out), (0, [0.0; 8]));
    mixer.seek(4);
    assert_eq!((mixer.fill(&mut out), out[0], out[1]), (1, 0.5, 0.0));
}

#[test]
fn keeps_a_mixer_as_it_was_made() {
    let mut timeline = Timeline::new(RATE).unwrap();
    timeline.add(Part::audio([0.25; 4], RATE).unwrap()).unwrap();
    let mut before = timeline.mixer();
    timeline.add(Part::audio([0.5; 6], RATE).unwrap()).unwrap();
    let mut out = [0.0; 6];
    assert_eq!(before.fill(&mut out), 4);
    assert_eq!(out, [0.25, 0.25, 0.25, 0.25, 0.0, 0.0]);
    assert_eq!(timeline.mixer().fill(&mut out), 6);
    assert_eq!(out, [0.75, 0.75, 0.75, 0.75, 0.5, 0.5]);
}

#[test]
fn refuses_what_does_not_fit() {
    assert_eq!(Timeline::new(7).unwrap_err(), Error::InvalidSampleRate(7));
    let mut timeline = Timeline::new(RATE).unwrap();
    let part = || Part::audio([0.5; 4], RATE).unwrap();
    timeline.add(part()).unwrap();
    for (part, error) in [
        (
            Part::audio([0.5; 4], 44_100).unwrap(),
            Error::InvalidSampleRate(44_100),
        ),
        (
            part().at(Micros(-1)),
            Error::InvalidStart {
                start: Micros(-1),
                at: 1,
            },
        ),
        (
            part().gain_db(48.1),
            Error::InvalidGain {
                gain_db: 48.1,
                at: Some(1),
            },
        ),
    ] {
        assert_eq!(timeline.add(part), Err(error));
    }
    assert!(timeline.add(part().gain_db(f64::NAN)).is_err());
    assert_eq!(timeline.samples(), 4);

    for sample in [f32::NAN, f32::NEG_INFINITY] {
        let part = Part::audio([0.0, 0.5, sample], RATE);
        assert_eq!(part.unwrap_err(), Error::InvalidAudio { at: 2 });
    }

    let session = Session::new(RATE).unwrap();
    let plan = plans(&session).remove(3);
    let short = plan.clips()[0].samples() - 1;
    let part = Part::plan(plan.clone(), |_| Some(vec![0.0; short].into()));
    assert_eq!(
        part.unwrap_err(),
        Error::InvalidClip {
            at: 0,
            samples: short
        }
    );
    let error = Error::InvalidClip { at: 0, samples: 0 };
    assert_eq!(Part::plan(plan.clone(), |_| None).unwrap_err(), error);
    let longer = Part::plan(plan, |_| Some(vec![0.0; short + 100].into()));
    assert!(longer.is_ok());
}

#[test]
fn tells_what_it_holds() {
    let start = Micros(33_333);
    let part = Part::audio(vec![0.5; 7], RATE).unwrap();
    assert_eq!((part.start(), part.gain()), (Micros(0), 0.0));
    let part = part.at(start).gain_db(-3.0);
    assert_eq!((part.start(), part.gain()), (start, -3.0));
    assert_eq!((part.samples(), part.sample_rate()), (7, RATE));

    let mut timeline = Timeline::new(RATE).unwrap();
    timeline.add(part).unwrap();
    assert_eq!(timeline.sample_at(start), 1599);
    assert_eq!(timeline.sample_at(Micros(-5)), 0);
    let mut mixer = timeline.mixer();
    assert_eq!((mixer.samples(), mixer.sample_rate()), (1606, RATE));
    mixer.seek(timeline.sample_at(start) - 1);
    let mut out = [1.0; 2];
    mixer.fill(&mut out);
    assert!(out[0] == 0.0 && out[1] > 0.0);
}
