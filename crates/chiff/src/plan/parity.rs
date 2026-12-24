//! The planner against Tontreffer's requests (fixtures/planner.txt): the
//! clips it plans and their mix by the formula of [`crate::Plan`]; for
//! melodies, the clips and their placements.

use crate::fixtures::{BIT_EXACT, double, fields, int, libm_matches, sound_miss};
use crate::plan::mix::{self, span};
use crate::plan::rules::as_timed;
use crate::{
    Clarinet, ClarinetSound, Direction, Event, Flute, Guitar, GuitarAttack, GuitarKind, Hand, Harp,
    Harpsichord, Instrument, InstrumentKind, Lead, Micros, Onset, Piano, Pitch, PlainTone, Plan,
    Session, Skip, Sound, Style, Track, TrackChord, TrackNote, Tuning, TuningTable,
};

const PLANNER: &str = include_str!("../../fixtures/planner.txt");

fn instrument(name: &str) -> Instrument {
    match name {
        "piano" => Instrument::Piano(Piano::default()),
        "cembalo" => Instrument::Harpsichord(Harpsichord::default()),
        "guitar" => Instrument::Guitar(Guitar::default()),
        "harp" => Instrument::Harp(Harp::default()),
        other => panic!("no instrument {other}"),
    }
}

fn keys(field: &str) -> Vec<Pitch> {
    field
        .split(',')
        .map(|k| Pitch::Key(k.parse().unwrap()))
        .collect()
}

/// The Hz of each clip of `plan`.
fn clip_hz(plan: &Plan) -> Vec<Vec<f64>> {
    plan.clips()
        .iter()
        .map(|clip| match clip.sound() {
            Sound::Note(note) => vec![note.hz],
            Sound::Chord(chord) => chord.hz.clone(),
            _ => unreachable!(),
        })
        .collect()
}

fn direction(field: &str) -> Direction {
    match field {
        "rising" => Direction::Rising,
        _ => Direction::Falling,
    }
}

fn hz_of(field: &str) -> Vec<f64> {
    field.split(',').map(double).collect()
}

/// `plan` rendered and mixed whole.
fn mix(session: &Session, plan: &Plan) -> Vec<f32> {
    let mut renderer = session.renderer();
    let rendered: Vec<Vec<f32>> = plan
        .clips()
        .iter()
        .map(|clip| renderer.render_clip(clip).unwrap().samples)
        .collect();
    let clips: Vec<&[f32]> = rendered.iter().map(Vec::as_slice).collect();
    span(
        plan.placements(),
        plan.fade_out(),
        &clips,
        0,
        plan.samples(),
    )
}

/// Bit for bit against Tontreffer on the fixtures' platform: notes and
/// chords before their release fade; on the guitar, whose sound is
/// chiff's own, the plan alone.
#[test]
fn plans_and_mixes_as_tontreffer() {
    let mut lines = fields(PLANNER).peekable();
    let mut cases = 0;
    while let Some(head) = lines.next() {
        let name = format!("{} {}", head[0], head[1]);
        let session = Session::new(int(head[2]) as u32)
            .unwrap()
            .a4(double(head[3]));
        let mut body = Vec::new();
        while let Some(line) = lines
            .next_if(|line| !["strum", "note", "chord", "melody", "harmony"].contains(&line[0]))
        {
            body.push(line);
        }
        if ["melody", "harmony"].contains(&head[0]) {
            continue;
        }
        let clips: Vec<_> = body.iter().filter(|l| l[0] == "layer").collect();
        let last = body.last().unwrap();
        let (session, track) = match head[0] {
            "strum" => {
                let kind = match head[4] {
                    "steel" => GuitarKind::FlatTop,
                    _ => GuitarKind::Classical,
                };
                let mut guitar = Guitar::default().kind(kind);
                match head[5] {
                    "pick" => guitar = guitar.attack(GuitarAttack::Pick),
                    "finger" => guitar = guitar.attack(GuitarAttack::Finger),
                    _ => {}
                }
                let session = match head[6] {
                    "equal" => session,
                    offsets => {
                        let offsets: Vec<f64> = hz_of(offsets);
                        session.tuning(Tuning::Table(TuningTable::twelve(
                            offsets.try_into().unwrap(),
                        )))
                    }
                };
                let events = body
                    .iter()
                    .filter(|l| l[0] == "event")
                    .map(|l| {
                        Event::Chord(
                            TrackChord::new(keys(l[5]), Micros(int(l[1])), Micros(int(l[2])))
                                .direction(direction(l[3]))
                                .gain_db(double(l[4])),
                        )
                    })
                    .collect();
                let track = Track::new(Instrument::Guitar(guitar), Style::Strums, events)
                    .gain_db(double(head[7]));
                (session, track)
            }
            "note" => {
                let (key, cents) = (int(head[5]) as u8, double(head[6]));
                let pitch = if cents == 0.0 {
                    Pitch::Key(key)
                } else {
                    Pitch::Exact { key, cents }
                };
                let note = TrackNote::new(pitch, Micros(0), Micros(int(head[7])));
                let events = vec![Event::Note(note)];
                (
                    session,
                    Track::new(instrument(head[4]), Style::Single, events),
                )
            }
            _ => {
                let chord = TrackChord::new(keys(head[6]), Micros(0), Micros(int(head[5])));
                let events = vec![Event::Chord(chord)];
                (
                    session,
                    Track::new(instrument(head[4]), Style::Single, events),
                )
            }
        };
        let plan = session.plan(&track).unwrap();
        // The app's layers of a keyboard's chord are its notes; chiff's clip
        // is the chord, levelled as one sound.
        let keyboard = head[0] == "chord" && ["piano", "cembalo"].contains(&head[4]);
        let want: Vec<Vec<f64>> = match keyboard {
            true => vec![clips.iter().flat_map(|l| hz_of(l[1])).collect()],
            false => clips.iter().map(|l| hz_of(l[1])).collect(),
        };
        let got = clip_hz(&plan);
        assert_eq!(got.len(), want.len(), "{name}");
        for (got, want) in got.iter().zip(&want) {
            assert_eq!(got.len(), want.len(), "{name}");
            assert!(
                got.iter().zip(want).all(|(&g, &w)| libm_matches(g, w)),
                "{name}"
            );
        }
        if head[0] == "strum" {
            let directions = plan.clips().iter().map(|clip| match clip.sound() {
                Sound::Chord(chord) => chord.direction,
                _ => unreachable!(),
            });
            let want = clips.iter().map(|l| direction(l[2]));
            assert!(directions.eq(want), "{name}");
        } else if !keyboard {
            assert_eq!(plan.placements().len(), clips.len(), "{name}");
            let gains = plan.placements().iter().map(|p| p.gain);
            let want = clips.iter().map(|l| double(l[2]));
            assert!(gains.zip(want).all(|(g, w)| libm_matches(g, w)), "{name}");
        }
        cases += 1;
        if !BIT_EXACT || track.instrument.kind() == InstrumentKind::Guitar {
            continue;
        }
        let mixed = match plan.clips()[0].sound() {
            Sound::Chord(chord) if keyboard => session
                .renderer()
                .keys_together(chord, &vec![Micros(0); chord.hz.len()])
                .unwrap(),
            _ => mix(&session, &plan),
        };
        let got = match last[0] {
            "mix" => &mixed[..],
            _ => &mixed[..int(last[1]) as usize],
        };
        assert_eq!(sound_miss(got, "hashed", &last[1..]), None, "{name}");
    }
    assert_eq!(cases, 11);
}

fn melody_instrument(name: &str) -> Instrument {
    match name {
        "flute" => Instrument::Flute(Flute::default()),
        "clarinet" => Instrument::Clarinet(Clarinet::default().sound(ClarinetSound::Tontreffer)),
        "tone" => Instrument::PlainTone(PlainTone::default()),
        other => instrument(other),
    }
}

/// Against Tontreffer's `SequenceRequest` of the built-in songs' phrases,
/// fast and slow, and of notes after a rest and without weights: each
/// note's layer, by Hz and
/// attack share, and where, how long and how loud it sounds, where it is
/// read from and its glides.
#[test]
fn plans_melodies_as_tontreffer() {
    let heads = ["melody", "harmony"];
    let mut lines = fields(PLANNER)
        .skip_while(|line| line[0] != "melody")
        .peekable();
    let mut cases = 0;
    while let Some(head) = lines.next() {
        let name = format!("{} {}", head[0], head[1]);
        let mut body = Vec::new();
        while let Some(line) = lines.next_if(|line| !heads.contains(&line[0])) {
            body.push(line);
        }
        if head[0] != "melody" {
            continue;
        }
        let events = body
            .iter()
            .filter(|l| l[0] == "mnote")
            .map(|l| {
                let (start, length) = (Micros(int(l[1])), Micros(int(l[2])));
                let note = TrackNote::new(Pitch::Key(int(l[3]) as u8), start, length);
                Event::Note(match l[4] {
                    "-" => note,
                    weight => note.weight(double(weight)),
                })
            })
            .collect();
        let instrument = vibrato(melody_instrument(head[4]), head[7]);
        let track = Track::new(instrument, Style::Melody, events);
        let session = Session::new(int(head[2]) as u32)
            .unwrap()
            .a4(double(head[3]));
        let plan = session.plan(&track).unwrap();
        let places: Vec<_> = body.iter().filter(|l| l[0] == "place").collect();
        assert_layers(&name, &plan, &body, "mlayer");
        for (k, (want, got)) in places.iter().zip(plan.placements()).enumerate() {
            let skip = match want[10].split_once(':') {
                Some((from, within)) => Skip::RisingFrom {
                    from: int(from) as usize,
                    within: int(within) as usize,
                },
                None => Skip::At(int(want[6]) as usize),
            };
            assert_eq!(got.skip, skip, "{name}: note {k} skip");
            assert!(
                libm_matches(got.gain, double(want[4])),
                "{name}: note {k} gain"
            );
            let want = Placed::of(want, 9);
            assert_placed(
                &format!("{name}: note {k}"),
                &session,
                &plan,
                &head,
                got,
                &want,
            );
        }
        assert_eq!(plan.placements().len(), places.len(), "{name}");
        cases += 1;
    }
    assert_eq!(cases, 24);
}

fn vibrato(instrument: Instrument, cents: &str) -> Instrument {
    match instrument {
        Instrument::Flute(flute) => {
            Instrument::Flute(flute.vibrato(cents.parse::<f64>().unwrap() / 70.0))
        }
        other => other,
    }
}

/// The layers of `plan`'s clips, by Hz and attack share, against the
/// `kind` lines of `body`.
fn assert_layers(name: &str, plan: &Plan, body: &[Vec<&str>], kind: &str) {
    let mut want: Vec<_> = body
        .iter()
        .filter(|l| l[0] == kind)
        .map(|l| layer(double(l[1]), double(l[2])))
        .collect();
    let mut got: Vec<_> = plan
        .clips()
        .iter()
        .map(|clip| layer_in(body, kind, clip).unwrap_or(clip_layer(clip)))
        .collect();
    want.sort_unstable();
    got.sort_unstable();
    assert_eq!(got, want, "{name}: layers");
}

fn layer(hz: f64, share: f64) -> (u64, u64) {
    (hz.to_bits(), share.to_bits())
}

/// The layer of the `kind` lines of `body` that `clip` is, by its Hz as
/// [`libm_matches`] and its attack share, if any.
fn layer_in(body: &[Vec<&str>], kind: &str, clip: &crate::Clip) -> Option<(u64, u64)> {
    let (hz, share) = clip_layer(clip);
    body.iter()
        .filter(|l| l[0] == kind)
        .map(|l| layer(double(l[1]), double(l[2])))
        .find(|want| want.1 == share && libm_matches(f64::from_bits(hz), f64::from_bits(want.0)))
}

fn clip_layer(clip: &crate::Clip) -> (u64, u64) {
    match clip.sound() {
        Sound::Note(note) => match note.onset {
            Onset::Natural => layer(note.hz, 1.0),
            Onset::Tongued { attack_fraction } => layer(note.hz, attack_fraction),
        },
        _ => unreachable!(),
    }
}

/// A placement as the app wrote it: where, how long and how loud, where it
/// is read from and its glides.
#[derive(Debug, PartialEq)]
struct Placed {
    at: u64,
    count: usize,
    fade: usize,
    level: f64,
    skip: usize,
    glides: Vec<(i64, usize, f64)>,
}

impl Placed {
    /// From a `place` line, its glides in field `glides`.
    fn of(line: &[&str], glides: usize) -> Self {
        Placed {
            at: int(line[1]) as u64,
            count: int(line[2]) as usize,
            fade: int(line[3]) as usize,
            level: double(line[5]),
            skip: int(line[6]) as usize,
            glides: match line[glides] {
                "-" => Vec::new(),
                glides => glides
                    .split(',')
                    .map(|g| {
                        let g: Vec<_> = g.split(':').collect();
                        (int(g[0]), int(g[1]) as usize, double(g[2]))
                    })
                    .collect(),
            },
        }
    }
}

/// `got` of `plan` against `want`: a tongued note going on is the app's
/// one layer of its start crossfaded into its own attack's, chiff's clip of
/// the start going on as that of its own attack; a slurred note's entry
/// resolved on the clip as read.
fn assert_placed(
    name: &str,
    session: &Session,
    plan: &Plan,
    head: &[&str],
    got: &crate::Placement,
    want: &Placed,
) {
    if let Some(on) = got.goes_on {
        let start = plan.clips()[got.clip].samples() as i64;
        let (from, over) = (int(head[5]), int(head[6]));
        assert_eq!(
            (on.from as i64, on.over as i64),
            (from, over.min(start - from)),
            "{name} goes on"
        );
        let hz = |clip: usize| match plan.clips()[clip].sound() {
            Sound::Note(note) => (note.hz.to_bits(), note.onset == Onset::Natural),
            _ => unreachable!(),
        };
        assert_eq!(
            (hz(on.clip), hz(got.clip).0),
            ((hz(got.clip).0, true), hz(got.clip).0),
            "{name} goes on as its own attack"
        );
    }
    let skip = match got.skip {
        Skip::At(skip) => skip,
        Skip::RisingFrom { .. } if !BIT_EXACT => want.skip,
        Skip::RisingFrom { .. } => {
            let mut renderer = session.renderer();
            let mut render =
                |clip: usize| renderer.render_clip(&plan.clips()[clip]).unwrap().samples;
            let start = render(got.clip);
            let read = match got.goes_on {
                Some(on) => mix::going_on(&start, &render(on.clip), on),
                None => start,
            };
            got.skip.resolve(&read)
        }
    };
    let times = |p: &Placed| {
        let glides: Vec<_> = p.glides.iter().map(|&(at, over, _)| (at, over)).collect();
        (p.at, p.count, p.fade, p.skip, glides)
    };
    let got = Placed {
        at: got.at,
        count: got.count,
        fade: got.fade_out,
        level: got.level,
        skip,
        glides: got.glides.iter().map(|g| (g.at, g.over, g.to)).collect(),
    };
    assert_eq!(times(&got), times(want), "{name}");
    assert!(
        libm_matches(got.level, want.level)
            && got
                .glides
                .iter()
                .zip(&want.glides)
                .all(|(g, w)| libm_matches(g.2, w.2)),
        "{name}: level and glides"
    );
}

/// The track of a `harmony` head and its `hnote` and `sung` lines.
fn harmony_track(head: &[&str], body: &[Vec<&str>]) -> Track {
    let events = body
        .iter()
        .filter(|l| l[0] == "hnote")
        .map(|l| {
            let (start, length) = (Micros(int(l[1])), Micros(int(l[2])));
            let note = TrackNote::new(Pitch::Key(int(l[3]) as u8), start, length)
                .weight(double(l[4]))
                .hand(if l[5] == "l" {
                    Hand::Lower
                } else {
                    Hand::Upper
                });
            Event::Note(note)
        })
        .collect();
    let lead = match head[8] {
        "none" => Lead::None,
        "highest" => Lead::Highest,
        _ => Lead::Given(
            body.iter()
                .filter(|l| l[0] == "sung")
                .map(|l| (Micros(int(l[1])), Pitch::Key(int(l[2]) as u8)))
                .collect(),
        ),
    };
    let instrument = vibrato(melody_instrument(head[4]), head[7]);
    let mut track = Track::new(instrument, Style::Harmony(lead), events)
        .tempo_factor(f64::from_bits(u64::from_str_radix(head[9], 16).unwrap()));
    if head[10] != "-" {
        track = track.fade_out_at(Micros(int(head[10])));
    }
    if head[13] != "-" {
        track = track.sections(head[13].split(',').map(|s| Micros(int(s))).collect());
    }
    assert_eq!(head[14], "equal");
    track
}

/// Against Tontreffer's `TrackRequest` of block chords of a built-in song
/// on the piano, slow and fast, and the harp, and of its chord reference,
/// of two hands with a sung line on the piano and the guitar, faster,
/// faded and with the highest or no lead on the piano, of a line with a
/// chord on the flute and the plain tone, and of the winds' parts of gaps
/// and of a song: each layer, by Hz and attack share, where, how long and
/// how loud each placement sounds, where it is read from and its glides,
/// and the whole mix of clips as long as chiff renders them.
#[test]
fn plans_harmony_as_tontreffer() {
    let mut lines = fields(PLANNER)
        .skip_while(|line| line[0] != "harmony")
        .peekable();
    let mut cases = 0;
    while let Some(head) = lines.next() {
        let name = format!("{} {}", head[0], head[1]);
        let mut body = Vec::new();
        while let Some(line) = lines.next_if(|line| line[0] != "harmony") {
            body.push(line);
        }
        let session = Session::new(int(head[2]) as u32)
            .unwrap()
            .a4(double(head[3]));
        let track = harmony_track(&head, &body);
        let own = track.instrument.kind() == InstrumentKind::Guitar;
        let plan = session.plan(&track).unwrap();
        let ends = body.iter().find(|l| l[0] == "ends").unwrap();
        assert_eq!(plan.samples(), int(ends[1]) as u64, "{name}: length");
        assert_layers(&name, &plan, &body, "hlayer");
        for clip in plan.clips() {
            let want = body
                .iter()
                .find(|l| {
                    l[0] == "hlayer"
                        && Some(layer(double(l[1]), double(l[2])))
                            == layer_in(&body, "hlayer", clip)
                })
                .unwrap();
            if !own {
                assert_eq!(clip.samples(), int(want[3]) as usize, "{name}: clip length");
            }
        }
        let key = |at: u64, layer: (u64, u64), count: usize| (at, layer, count);
        let mut want: Vec<_> = body
            .iter()
            .filter(|l| l[0] == "place")
            .map(|l| {
                let layer = layer(double(l[7]), double(l[8]));
                (key(int(l[1]) as u64, layer, int(l[2]) as usize), l)
            })
            .collect();
        let mut got: Vec<_> = plan
            .placements()
            .iter()
            .map(|p| {
                let clip = &plan.clips()[p.clip];
                let layer = layer_in(&body, "hlayer", clip).unwrap_or(clip_layer(clip));
                (key(p.at, layer, p.count), p)
            })
            .collect();
        want.sort_by_key(|&(key, _)| key);
        got.sort_by_key(|&(key, _)| key);
        assert_eq!(got.len(), want.len(), "{name}: placements");
        for (k, ((got_key, got), (want_key, want))) in got.iter().zip(&want).enumerate() {
            assert_eq!(got_key, want_key, "{name}: placement {k}");
            assert!(
                libm_matches(got.gain, double(want[4])),
                "{name}: placement {k} gain"
            );
            let want = Placed::of(want, 9);
            assert_placed(
                &format!("{name}: placement {k}"),
                &session,
                &plan,
                &head,
                got,
                &want,
            );
        }
        cases += 1;
        if !BIT_EXACT || own {
            continue;
        }
        let mix_line = body.iter().find(|l| l[0] == "mix").unwrap();
        let mixed = mix(&session, &plan);
        assert_eq!(sound_miss(&mixed, "hashed", &mix_line[1..]), None, "{name}");
    }
    assert_eq!(cases, 23);
}

/// Against Tontreffer's timing of a harmony's gaps and chord window
/// (`TrackRequest`'s `_asTimed`) at tempo factors of songs and runs
/// where dividing and multiplying by the inverse round apart: at an exact
/// half (song 120 bpm, run 116, 250 ms), for each of 15, 30 and 250 ms
/// either way, and at the slowest and fastest tempos.
#[test]
fn times_harmonies_as_tontreffer() {
    let mut cases = 0;
    for line in fields(PLANNER).filter(|line| line[0] == "timed") {
        let factor = f64::from_bits(u64::from_str_radix(line[1], 16).unwrap());
        assert_eq!(
            as_timed(Micros(int(line[2])), factor),
            Micros(int(line[3])),
            "{line:?}"
        );
        cases += 1;
    }
    assert_eq!(cases, 8);
}
