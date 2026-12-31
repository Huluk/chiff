use std::sync::Arc;

use super::level::PEAK_BLOCK;
use super::*;
use crate::plan::mix::span;
use crate::{
    Clarinet, Claves, Event, Flute, Guitar, Harp, Harpsichord, Instrument, Lead, Micros, NoteEnd,
    Piano, Pitch, Session, Spread, Strength, Style, Track, TrackChord, TrackHit, TrackNote,
};

mod room;

const RATE: u32 = 48_000;

/// A triangle wave of `period` samples at `base`, at another level over
/// each of `spans`.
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

/// `sum` held at the peak limit by the rule of doc/dev/planner.md, written the
/// long way: every cell of 1 ms over the limit pulls the gain at the start
/// of the cells around it, and the deepest pull holds.
fn held_by_the_rule(sum: &[f32], cell: usize) -> Vec<f32> {
    let limit = crate::synth::loudness::MAX_PEAK;
    let mut gains = vec![1.0f64; sum.len() / cell + 2];
    for (b, samples) in sum.chunks(cell).enumerate() {
        let need = limit / peak(samples);
        if need >= 1.0 {
            continue;
        }
        for (q, gain) in gains.iter_mut().enumerate() {
            let before = (b as f64 - 1.0 - q as f64) / 5.0;
            let after = (q as f64 - b as f64 - 1.0) / 200.0;
            let share = before.max(after).clamp(0.0, 1.0);
            *gain = gain.min(need + (1.0 - need) * share);
        }
    }
    sum.iter()
        .enumerate()
        .map(|(i, &s)| {
            let (q, t) = (i / cell, (i % cell) as f64 / cell as f64);
            (f64::from(s) * (gains[q] + (gains[q + 1] - gains[q]) * t)) as f32
        })
        .collect()
}

fn near(got: &[f32], want: &[f32]) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-6)
}

/// One loud cell, two whose pulls overlap, one at the very end, and a loud
/// piece throughout.
#[test]
fn holds_the_peak_by_its_rule() {
    let cases = [
        wave(24_000, 109, 0.5, &[(12_010, 12_150, 1.2)]),
        wave(24_000, 109, 0.5, &[(6000, 6100, 1.0), (9000, 9050, 1.6)]),
        wave(20_017, 7, 0.6, &[(20_000, 20_017, 1.1)]),
        wave(48_000, 97, 2.0, &[(0, 16_000, 1.05), (16_000, 32_000, 1.4)]),
    ];
    for (i, samples) in cases.into_iter().enumerate() {
        let want = held_by_the_rule(&samples, 48);
        let mut timeline = Timeline::new(RATE).unwrap();
        timeline
            .add(Part::audio(samples.clone(), RATE).unwrap())
            .unwrap();
        let held = whole(&timeline);
        assert!(near(&held, &want), "case {i}");
        assert!(peak(&held) <= 0.89, "case {i}");
        assert_ne!(held, samples.to_vec(), "case {i}: nothing to hold");
    }
}

/// Parts at their starts and gains, silence between them, held where their
/// sum is too loud.
#[test]
fn sums_the_parts_and_holds_the_sum() {
    let parts = [
        (0, 0.0, wave(9_000, 109, 0.5, &[])),
        (50_000, -3.0, wave(12_000, 61, 0.8, &[])),
        (50_010, 2.0, wave(4_000, 47, 0.6, &[])),
        (900_000, 0.0, wave(2_000, 83, 0.3, &[])),
    ];
    let mut timeline = Timeline::new(RATE).unwrap();
    let mut sum = vec![0f32; 43_200 + 2_000];
    for (at, gain_db, samples) in &parts {
        let from = (at * 48 + 500) / 1000;
        for (to, &s) in sum[from..].iter_mut().zip(samples.iter()) {
            *to += (f64::from(s) * 10f64.powf(gain_db / 20.0)) as f32;
        }
        let part = Part::audio(samples.clone(), RATE).unwrap();
        timeline
            .add(part.at(Micros(*at as i64)).gain_db(*gain_db))
            .unwrap();
    }
    assert!(peak(&sum) > 0.89);
    assert!(near(&whole(&timeline), &held_by_the_rule(&sum, 48)));
}

/// A flute melody that slurs and goes on, a clarinet's, a harp cut by its
/// track's fade, and claves.
fn tracks() -> [Track; 4] {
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
    [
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
    ]
}

/// `track` mixed by the formula of its plan, each clip rendered by itself.
fn mixed(session: &Session, track: &Track) -> Vec<f32> {
    let plan = session.plan(track).unwrap();
    let mut renderer = session.renderer();
    let clips = plan.clips().iter();
    let clips: Vec<Vec<f32>> = clips
        .map(|clip| renderer.render_clip(clip).unwrap().samples)
        .collect();
    let slices: Vec<&[f32]> = clips.iter().map(Vec::as_slice).collect();
    let placements = plan.placements();
    span(placements, plan.fade_out(), &slices, 0, plan.samples())
}

/// The tracks together, too loud where they meet.
fn piece() -> Timeline {
    let session = Session::new(RATE).unwrap();
    let mut timeline = Timeline::new(RATE).unwrap();
    for (i, track) in tracks().iter().enumerate() {
        let part = Part::track(&session, track).unwrap();
        let start = Micros(i as i64 * 12_345);
        timeline.add(part.at(start).gain_db(6.0)).unwrap();
    }
    render(&timeline);
    timeline
}

#[test]
fn mixes_a_track_by_the_formula_of_its_plan() {
    let session = Session::new(RATE).unwrap();
    let [slurred, _, faded, _] = tracks().map(|track| session.plan(&track).unwrap());
    assert!(slurred.placements().iter().any(|p| p.goes_on.is_some()));
    assert!(faded.fade_out().is_some());
    for track in tracks() {
        let mut timeline = Timeline::new(RATE).unwrap().unlimited();
        timeline
            .add(Part::track(&session, &track).unwrap())
            .unwrap();
        render(&timeline);
        assert_eq!(bits(&whole(&timeline)), bits(&mixed(&session, &track)));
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
fn measures_the_peak_a_mixer_gives() {
    let limited = piece();
    let free = limited.clone().unlimited();
    for timeline in [&limited, &free] {
        assert_eq!(f64::from(timeline.peak()), peak(&whole(timeline)));
    }
    assert!(limited.peak() <= 0.89 && free.peak() > 0.89);
}

#[test]
fn measures_the_peak_of_any_sum() {
    let of = |parts: &[(usize, &[f32])]| {
        let mut timeline = Timeline::new(RATE).unwrap().unlimited();
        for (at, samples) in parts {
            let start = Micros((at * 1_000_000 / RATE as usize) as i64);
            assert_eq!(timeline.sample_at(start), *at as u64);
            let part = Part::audio(*samples, RATE).unwrap();
            timeline.add(part.at(start)).unwrap();
        }
        timeline.peak()
    };
    assert_eq!(of(&[]), 0.0);
    assert_eq!(of(&[(0, &[])]), 0.0);
    assert_eq!(of(&[(0, &[0.75, 0.5]), (0, &[0.75, -0.5])]), 1.5);
    assert_eq!(of(&[(0, &[0.25, -0.75, 0.5])]), 0.75);
    // The last sample, of a block filled in part and of one just full.
    for samples in [PEAK_BLOCK + 48, 2 * PEAK_BLOCK] {
        let mut late = vec![0.125; samples];
        late[samples - 1] = -0.5;
        assert_eq!(of(&[(0, &late)]), 0.5);
    }
    assert_eq!(of(&[(0, &[0.125]), (2 * 48_000, &[0.25])]), 0.25);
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

/// Two voices with repeats and chords on each instrument whose releases
/// take their notes' levels.
fn keyed_tracks() -> Vec<Track> {
    let note = |key, start, length| {
        let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
        Event::Note(TrackNote::new(Pitch::Key(key), start, length))
    };
    let upper = [
        note(64, 0, 200),
        note(67, 0, 200),
        note(64, 200, 200),
        note(67, 200, 200),
        note(72, 400, 500),
    ];
    let lower = [note(48, 0, 400), note(64, 400, 1500)];
    [
        Instrument::Piano(Piano::default()),
        Instrument::Harpsichord(Harpsichord::default()),
        Instrument::Guitar(Guitar::default()),
    ]
    .into_iter()
    .flat_map(|instrument| {
        [&upper[..], &lower[..]].map(|events| {
            Track::new(
                instrument.clone(),
                Style::Harmony(Lead::None),
                events.to_vec(),
            )
            .note_end(NoteEnd::Release)
        })
    })
    .collect()
}

/// Strums let go once their last string is struck, and before the finger
/// has slipped off it.
fn strums() -> Vec<Track> {
    [355, 300]
        .map(|last| {
            let keys = [40, 47, 52].map(Pitch::Key).to_vec();
            let offsets = [0, 200, last].map(Micros::from_millis).to_vec();
            let chord = TrackChord::new(keys, Micros(0), Micros::from_millis(360));
            let chord = Event::Chord(chord.spread(Spread::Offsets(offsets)));
            let guitar = Instrument::Guitar(Guitar::default());
            Track::new(guitar, Style::Single, vec![chord]).note_end(NoteEnd::Release)
        })
        .to_vec()
}

fn on_demand(session: &Session, tracks: &[Track]) -> Timeline {
    let mut timeline = Timeline::new(session.sample_rate()).unwrap();
    for (i, track) in tracks.iter().enumerate() {
        let start = Micros(i as i64 * 12_345);
        let part = Part::track(session, track).unwrap();
        timeline.add(part.at(start).gain_db(3.0)).unwrap();
    }
    timeline
}

fn render(timeline: &Timeline) -> usize {
    let mut rendered = 0;
    while timeline.render_next(0).unwrap() {
        rendered += 1;
    }
    rendered
}

#[test]
fn renders_tracks_as_their_plans_sound() {
    let session = Session::new(RATE).unwrap();
    for tracks in [tracks().to_vec(), keyed_tracks(), strums()] {
        let timeline = on_demand(&session, &tracks);
        let mut want = Timeline::new(RATE).unwrap();
        for (i, track) in tracks.iter().enumerate() {
            // As audio it starts where the timeline does, its lead-in there silent.
            let at = Micros(i as i64 * 12_345);
            let begins = timeline.sample_at(at) - session.plan(track).unwrap().lead_in();
            let mut sound = vec![0.0; begins as usize];
            sound.extend(mixed(&session, track));
            let part = Part::audio(sound, RATE).unwrap();
            want.add(part.gain_db(3.0)).unwrap();
        }
        assert_eq!(timeline.samples(), want.samples());
        render(&timeline);
        assert_eq!(bits(&whole(&timeline)), bits(&whole(&want)));
    }
}

#[test]
fn plays_while_it_renders() {
    let session = Session::new(RATE).unwrap();
    let done = on_demand(&session, &tracks());
    render(&done);
    for free in [false, true] {
        let done = if free {
            done.clone().unlimited()
        } else {
            done.clone()
        };
        let want = whole(&done);
        let timeline = on_demand(&session, &tracks());
        let timeline = if free { timeline.unlimited() } else { timeline };
        assert_eq!((timeline.ready(0), timeline.ready(70_000)), (0, 70_000));
        assert_eq!(timeline.measure(), None);

        let mut mixer = timeline.mixer();
        let mut out = Vec::new();
        let mut block = [1.0; 700];
        let mut short = 0;
        loop {
            let ready = timeline.ready(0);
            loop {
                let count = mixer.fill(&mut block);
                assert!(block[count..].iter().all(|&s| s == 0.0));
                out.extend_from_slice(&block[..count]);
                if count == 0 {
                    break;
                }
            }
            assert_eq!((out.len() as u64, mixer.position()), (ready, ready));
            short += usize::from(ready < timeline.samples());
            if !timeline.render_next(mixer.position()).unwrap() {
                break;
            }
        }
        assert!(short > 5);
        assert_eq!(bits(&out), bits(&want));
        assert!(timeline.measure().is_some());
    }
}

#[test]
fn renders_from_where_it_is_played() {
    let session = Session::new(RATE).unwrap();
    let all = on_demand(&session, &tracks());
    let count = render(&all);
    let want = whole(&all);

    let timeline = on_demand(&session, &tracks());
    let from = 70_000;
    let mut rendered = 0;
    while timeline.render_next(from).unwrap() {
        rendered += 1;
    }
    assert!(0 < rendered && rendered < count);
    assert_eq!(timeline.ready(from), timeline.samples());
    assert!(timeline.ready(0) < from);
    let mut mixer = timeline.mixer();
    mixer.seek(from);
    let mut out = vec![0.0; want.len() - from as usize];
    assert_eq!(mixer.fill(&mut out), out.len());
    assert_eq!(bits(&out), bits(&want[from as usize..]));
    mixer.seek(0);
    assert!((mixer.fill(&mut out) as u64) < from);
    assert_eq!(render(&timeline), count - rendered);
    mixer.seek(0);
    assert_eq!(mixer.fill(&mut out), out.len());
    assert!(!timeline.render_next(u64::MAX).unwrap());
}

#[test]
fn renders_on_several_threads_each_sound_once() {
    let session = Session::new(RATE).unwrap();
    let one = on_demand(&session, &keyed_tracks());
    let count = render(&one);
    let timeline = on_demand(&session, &keyed_tracks());
    let rendered: usize = std::thread::scope(|scope| {
        let threads = [(); 3].map(|()| scope.spawn(|| render(&timeline)));
        threads.map(|thread| thread.join().unwrap()).iter().sum()
    });
    assert_eq!(rendered, count);
    assert_eq!(bits(&whole(&timeline)), bits(&whole(&one)));
}

#[test]
fn shares_sounds_between_tracks_and_timelines() {
    let session = Session::new(RATE).unwrap();
    let hold = |length| {
        let (start, length) = (Micros(0), Micros::from_millis(length));
        Track::new(
            Instrument::Harp(Harp::default()),
            Style::Harmony(Lead::None),
            vec![Event::Note(TrackNote::new(Pitch::Key(60), start, length))],
        )
        .note_end(NoteEnd::Fade)
    };
    let (short, long) = (hold(700), hold(2000));
    for tracks in [[&short, &long], [&long, &short]] {
        let timeline = on_demand(&session, &tracks.map(Track::clone));
        assert_eq!(render(&timeline), 1);
        let mut alone = Timeline::new(RATE).unwrap();
        for (i, track) in tracks.into_iter().enumerate() {
            let lone = Timeline::new(RATE).unwrap();
            let mut lone = lone.unlimited();
            lone.add(Part::track(&session, track).unwrap()).unwrap();
            render(&lone);
            let part = Part::audio(whole(&lone), RATE).unwrap();
            let start = Micros(i as i64 * 12_345);
            alone.add(part.at(start).gain_db(3.0)).unwrap();
        }
        assert_eq!(bits(&whole(&timeline)), bits(&whole(&alone)));
    }

    // One a mixer waits for stays.
    let mut timeline = on_demand(&session, std::slice::from_ref(&short));
    let mut mixer = timeline.mixer();
    timeline.add(Part::track(&session, &long).unwrap()).unwrap();
    assert_eq!(render(&timeline), 2);
    assert_eq!(mixer.fill(&mut vec![0.0; 40_000]), mixer.samples() as usize);

    let all = on_demand(&session, &tracks());
    render(&all);
    let mut fewer = Timeline::sharing(&all);
    assert_eq!((fewer.samples(), fewer.sample_rate()), (0, RATE));
    for track in &tracks()[..2] {
        let part = Part::track(&session, track).unwrap();
        fewer.add(part.gain_db(-6.0)).unwrap();
    }
    assert_eq!(render(&fewer), 0);
    assert_eq!(fewer.ready(0), fewer.samples());
    let next = Timeline::sharing(&Timeline::sharing(&all));
    assert!(next.sounds.is_empty());
}

#[test]
fn measures_how_loud_it_is() {
    let sine: Vec<f32> = (0..RATE)
        .map(|i| (0.5 * (f64::from(i) * 0.13).sin()) as f32)
        .collect();
    let mut timeline = Timeline::new(RATE).unwrap();
    let silent = timeline.measure().unwrap();
    assert_eq!(
        (silent.loudest, silent.peak),
        (f64::NEG_INFINITY, f64::NEG_INFINITY)
    );
    timeline
        .add(Part::audio(sine.clone(), RATE).unwrap())
        .unwrap();
    let measured = timeline.measure().unwrap();
    let mut work = Vec::new();
    let want = crate::synth::loudness::loudest_of(&sine, RATE, &mut work);
    assert!((measured.loudest - want).abs() < 1e-9, "{measured:?}");
    assert!((measured.peak - 20.0 * 0.5f64.log10()).abs() < 1e-3);

    let session = Session::new(RATE).unwrap();
    let timeline = on_demand(&session, &tracks());
    assert_eq!(timeline.measure(), None);
    render(&timeline);
    assert!(timeline.measure().unwrap().peak <= -1.0);
    assert!(timeline.unlimited().measure().unwrap().peak > -1.0);
}

/// A repeat added at `held`, from the lead-in on, its sample turned to µs and rounded up,
/// has its 0 on that sample, at any rate: the release of the first sounds under it.
#[test]
fn tells_where_its_last_note_is_let_go() {
    for rate in [8_000, 22_050, 44_100, 48_000, 192_000] {
        let session = Session::new(rate).unwrap();
        let [track, ..] = tracks();
        let plan = session.plan(&track).unwrap();
        let part = Part::track(&session, &track).unwrap();
        assert_eq!((part.held(), part.samples()), (plan.held(), plan.samples()));
        assert!(part.held() < part.samples());

        let mut timeline = Timeline::new(rate).unwrap();
        assert_eq!(timeline.held(), 0);
        let at = Micros(123_457);
        timeline.add(part.clone().at(at)).unwrap();
        // The part alone starts within its first 123 ms.
        assert_eq!(timeline.lead_in(), 0);
        let own = part.held() - part.lead_in();
        let held = timeline.sample_at(at) + own;
        assert_eq!(timeline.held(), held);

        let again = Micros((held * 1_000_000).div_ceil(u64::from(rate)) as i64);
        assert_eq!(timeline.sample_at(again), held);
        timeline.add(part.clone().at(again)).unwrap();
        assert_eq!(timeline.held(), held + own);

        // From 0 on the lead-in takes its time, and what is there moves with it.
        let mut from_0 = Timeline::new(rate).unwrap();
        from_0.add(part.clone().at(Micros(1_000_000))).unwrap();
        let later = from_0.held();
        from_0.add(part.clone()).unwrap();
        assert_eq!(from_0.lead_in(), part.lead_in());
        assert_eq!(from_0.sample_at(Micros(0)), part.lead_in());
        assert_eq!(from_0.held(), later + part.lead_in());

        // Audio counts to its end, nothing of no samples at all.
        let end = timeline.samples() + 5;
        let from = Micros(60_000_000);
        timeline
            .add(Part::audio(vec![], rate).unwrap().at(from))
            .unwrap();
        assert_eq!(timeline.held(), held + own);
        timeline
            .add(Part::audio(vec![0.1; end as usize], rate).unwrap())
            .unwrap();
        assert_eq!(timeline.held(), end);
    }
}

/// Tracks and audio at pans of their own, one starting before the delay of
/// its far side has passed.
fn panned(session: &Session, stereo: Option<Stereo>) -> Timeline {
    let mut timeline = Timeline::new(RATE).unwrap();
    if let Some(stereo) = stereo {
        timeline = timeline.stereo(stereo).unwrap();
    }
    for (i, track) in tracks().iter().enumerate() {
        let start = Micros(i as i64 * 12_345);
        let part = Part::track(session, track).unwrap();
        let pan = [-1.0, 0.25, 1.0, 0.0][i];
        timeline.add(part.at(start).gain_db(3.0).pan(pan)).unwrap();
    }
    let click = Part::audio(wave(500, 31, 0.7, &[]), RATE).unwrap();
    timeline.add(click.at(Micros(60)).pan(-0.5)).unwrap();
    timeline
}

/// Each side is a mono piece of its own, its parts later and at the gains
/// [`Stereo`] says, held by the gain the louder side needs.
#[test]
fn mixes_each_side_and_holds_both_alike() {
    let session = Session::new(RATE).unwrap();
    let stereo = Stereo::default().level_db(9.0).delay(Micros(700));
    let timeline = panned(&session, Some(stereo));
    render(&timeline);
    let free = timeline.clone().unlimited();
    let frames = timeline.samples() as usize;

    let sides = [-1.0, 1.0].map(|side| {
        let mut sum = vec![0f32; frames];
        let mut add = |sound: &[f32], start: usize, gain_db: f64, pan: f64| {
            let near = if pan == 0.0 { 1.0 } else { pan.signum() };
            let quieter = 10f64.powf(-9.0 * pan.abs() / 20.0);
            let power = 1.0 + quieter * quieter;
            let (gain, late) = if side == near {
                (1.0, 0.0)
            } else {
                (quieter, 700.0 * pan.abs())
            };
            let gain = gain / power.sqrt() * 10f64.powf(gain_db / 20.0);
            let from = start + (late * 0.048) as usize;
            for (to, &s) in sum[from..].iter_mut().zip(sound) {
                *to = (f64::from(*to) + f64::from(s) * gain) as f32;
            }
        };
        for (i, track) in tracks().iter().enumerate() {
            let pan = [-1.0, 0.25, 1.0, 0.0][i];
            let at = timeline.sample_at(Micros(i as i64 * 12_345));
            let begins = at - session.plan(track).unwrap().lead_in();
            add(&mixed(&session, track), begins as usize, 3.0, pan);
        }
        let at = timeline.sample_at(Micros(60)) as usize;
        add(&wave(500, 31, 0.7, &[]), at, 0.0, -0.5);
        sum
    });
    let turns = |sides: &[Vec<f32>; 2]| -> Vec<f32> {
        let frames = sides[0].iter().zip(&sides[1]);
        frames.flat_map(|(&l, &r)| [l, r]).collect()
    };
    let whole = |timeline: &Timeline| {
        let mut out = vec![1.0; 2 * frames];
        assert_eq!(timeline.mixer().fill(&mut out), out.len());
        out
    };
    let want = turns(&sides);
    assert!(near(&whole(&free), &want));

    // Both sides by one gain: that of the louder of the two.
    let louder: Vec<f32> = want
        .chunks(2)
        .map(|frame| frame[0].abs().max(frame[1].abs()))
        .collect();
    assert!(peak(&louder) > 0.89);
    let gains = held_by_the_rule(&louder, 48);
    let want: Vec<f32> = (want.chunks(2).zip(gains.iter().zip(&louder)))
        .flat_map(|(frame, (held, louder))| {
            let gain = if *louder == 0.0 { 1.0 } else { held / louder };
            [frame[0] * gain, frame[1] * gain]
        })
        .collect();
    let held = whole(&timeline);
    assert!(near(&held, &want));
    assert!(timeline.peak() <= 0.89);

    // The same in any blocks, and from anywhere.
    for (timeline, want) in [(&free, whole(&free)), (&timeline, held)] {
        let mut mixer = timeline.mixer();
        assert_eq!(mixer.channels(), 2);
        let mut out = vec![1.0; want.len()];
        for block in out.chunks_mut(2 * 389) {
            assert_eq!(mixer.fill(block), block.len());
        }
        assert_eq!(bits(&out), bits(&want));
        assert_eq!(mixer.fill(&mut [1.0; 2]), 0);
        for from in [1, 3, 1000, frames - 20] {
            mixer.seek(from as u64);
            let mut block = [1.0; 2 * 20 + 1];
            assert_eq!(mixer.fill(&mut block), 40);
            assert_eq!(bits(&block[..40]), bits(&want[2 * from..][..40]));
            assert_eq!((block[40], mixer.position()), (0.0, from as u64 + 20));
        }
    }
}

#[test]
fn renders_in_stereo_what_the_later_side_needs() {
    let session = Session::new(RATE).unwrap();
    let stereo = Some(Stereo::default().delay(Micros(10_000)));
    let done = panned(&session, stereo).unlimited();
    render(&done);
    let mut want = vec![0.0; 2 * done.samples() as usize];
    done.mixer().fill(&mut want);

    // From every place, only what sounds from there on is rendered.
    for from in (0..done.samples()).step_by(4_799) {
        let timeline = panned(&session, stereo).unlimited();
        while timeline.render_next(from).unwrap() {}
        assert_eq!(timeline.ready(from), timeline.samples());
        let mut mixer = timeline.mixer();
        mixer.seek(from);
        let mut out = vec![0.0; want.len() - 2 * from as usize];
        assert_eq!(mixer.fill(&mut out), out.len(), "from {from}");
        assert_eq!(bits(&out), bits(&want[2 * from as usize..]));
    }
}

#[test]
fn is_as_loud_in_stereo_as_in_mono() {
    let session = Session::new(RATE).unwrap();
    let mono = panned(&session, None);
    assert_eq!(mono.channels(), 1);
    let stereo = panned(&session, Some(Stereo::default()));
    assert_eq!(stereo.channels(), 2);
    assert_eq!(Timeline::sharing(&stereo).channels(), 2);
    assert!((mono.estimate() - stereo.estimate()).abs() < 0.01);
    assert_eq!(mono.held(), stereo.held());

    for pan in [-1.0, -0.3, 0.0, 1.0] {
        let sound = wave(RATE as usize, 109, 0.5, &[]);
        let part = Part::audio(sound, RATE).unwrap().pan(pan);
        let measured = [None, Some(Stereo::default())].map(|stereo| {
            let mut timeline = Timeline::new(RATE).unwrap();
            timeline.add(part.clone()).unwrap();
            // Asked for before or after a part is added.
            if let Some(stereo) = stereo {
                timeline = timeline.stereo(stereo).unwrap();
            }
            timeline.measure().unwrap().loudest
        });
        assert!((measured[0] - measured[1]).abs() < 0.01, "{measured:?}");
    }
}

#[test]
fn refuses_a_pan_or_a_stereo_out_of_range() {
    let mut timeline = Timeline::new(RATE).unwrap();
    for pan in [-1.01, 1.01, f64::NAN] {
        let part = Part::audio([0.5; 4], RATE).unwrap().pan(pan);
        let refused = timeline.add(part).unwrap_err();
        assert!(matches!(refused, Error::InvalidPan { at: 0, .. }));
    }
    for (level_db, delay) in [
        (-0.1, 0),
        (48.1, 0),
        (f64::NAN, 0),
        (8.0, -1),
        (8.0, 10_001),
    ] {
        let stereo = Stereo::default().level_db(level_db).delay(Micros(delay));
        let refused = Timeline::new(RATE).unwrap().stereo(stereo).unwrap_err();
        assert!(matches!(refused, Error::InvalidStereo { .. }));
    }
    let widest = Stereo::default().level_db(48.0).delay(Micros(10_000));
    assert!(timeline.stereo(widest).is_ok());
}

/// A track rendered in one call is a timeline of it alone, its times those
/// of the timeline; one refused is refused alike.
#[test]
fn a_session_renders_a_track_as_a_timeline_of_it() {
    let session = Session::new(RATE).unwrap();
    let ms = Micros::from_millis;
    let track = |instrument, style, key| {
        let notes = [(key, 0, 100), (key + 2, 100, 100), (key + 4, 300, 500)];
        let event = |(key, start, length)| {
            // Above the peak limit.
            Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(length)).gain_db(12.0))
        };
        Track::new(instrument, style, notes.map(event).into())
    };
    for (instrument, style) in [
        (Instrument::Clarinet(Clarinet::default()), Style::Melody),
        (Instrument::Harp(Harp::default()), Style::Strums),
    ] {
        let track = track(instrument, style, 60);
        let mut timeline = Timeline::new(RATE).unwrap();
        timeline
            .add(Part::track(&session, &track).unwrap())
            .unwrap();
        while timeline.render_next(0).unwrap() {}
        let sound = session.render(&track).unwrap();
        assert_eq!(bits(&sound.samples), bits(&whole(&timeline)));
        assert_eq!(sound.held as u64, timeline.held());
        assert_eq!(sound.lead_in as u64, timeline.lead_in());
        assert_eq!(sound.sample_rate, RATE);
        assert!(sound.lead_in > 0 && peak(&sound.samples) > 0.5);
    }
    let piano = Instrument::Piano(Piano::default());
    let refused = track(piano, Style::Strums, 60);
    let error = Part::track(&session, &refused).unwrap_err();
    assert_eq!(session.render(&refused).unwrap_err(), error);
    let nothing = Track::new(refused.instrument, Style::Melody, vec![]);
    assert!(session.render(&nothing).unwrap().samples.is_empty());
}
