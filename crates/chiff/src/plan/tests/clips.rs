//! Which sounds a track is made of: one clip per sound, told apart by its id.

use super::*;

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
        "k1-flute_blend_v3ff0000000000000-r8-48000-n-407b800000000000-s0"
    );
    assert_eq!(
        id(Flute::default()
            .sound(FluteSound::Only(FluteKind::Piccolo))
            .vibrato(0.25)),
        "k1-flute_piccolo_v3fd0000000000000-r8-48000-n-407b800000000000-s0"
    );
}

/// Each firmness of the palm is a clip of its own; lifted, the id is as it was.
#[test]
fn tells_palm_mutes_apart() {
    for (firmness, palm) in [(0, ""), (40, "-palm40")] {
        let muted = crate::PalmMute::percent(firmness);
        let muted = TrackNote::new(Pitch::Key(57), ms(0), ms(1000)).palm_mute(muted);
        let track = Track::new(guitar(), Style::Single, vec![Event::Note(muted)]);
        let plan = session().plan(&track).unwrap();
        let id = plan.clips()[0].id().as_str();
        let named = format!("k1-guitar_flat_top-r9-48000-n-{}{palm}-s0", bits(57));
        assert_eq!(id, named);
    }
}

/// The open strings of a guitar and a cello are tuned to the session's A4, and
/// a clip's id says so where that is not 440 Hz.
#[test]
fn tunes_the_open_strings_to_the_session() {
    let cello = Instrument::Cello(crate::Cello::default());
    for (instrument, name) in [
        (guitar(), "k1-guitar_flat_top"),
        (cello, "k1-cello_3ff0000000000000"),
    ] {
        let track = Track::new(instrument.clone(), Style::Single, vec![note(57, 0, 1000)]);
        for (a4, strung) in [(440.0, "-r"), (415.0, "_strung")] {
            let session = session().a4(a4);
            let plan = session.plan(&track).unwrap();
            let clip = &plan.clips()[0];
            let id = clip.id().as_str();
            assert!(id.starts_with(&format!("{name}{strung}")), "{id}");
            let Some(Sound::Note(planned)) = clip.sound() else {
                panic!("a note")
            };
            let at_440 = Note {
                instrument: instrument.clone(),
                ..planned.clone()
            };
            let mut renderer = session.renderer();
            let at_440 = renderer.render(&Sound::Note(at_440)).unwrap().samples;
            let planned = renderer.render(clip.sound().unwrap()).unwrap().samples;
            assert_eq!(planned == at_440, a4 == 440.0, "{id}");
        }
    }
}

/// Where a keyboard map sets the pitch, the open strings follow it, not A4.
#[test]
fn tunes_the_open_strings_to_a_keyboard_map() {
    let map = "0\n0\n127\n60\n69\n415.0\n0\n";
    let mapped = TuningTable::scala("equal\n1\n100.0\n", Some(map)).unwrap();
    let mapped = session().tuning(Tuning::Table(mapped));
    let cello = Instrument::Cello(crate::Cello::default());
    for instrument in [guitar(), cello] {
        assert_eq!(
            mapped.strung(instrument.clone()),
            session().a4(415.0).strung(instrument)
        );
    }
}

/// The strings that ring along with the pedal down are tuned as the session
/// tunes, and a clip's id says so where that is not equal temperament at 440
/// Hz; with the pedal up nothing depends on it.
#[test]
fn tunes_the_strings_that_ring_along() {
    let mut meantone = [0.0; 12];
    meantone[3] = 20.5;
    let meantone = Tuning::Table(TuningTable::twelve(meantone));
    let clip = |session: &Session, down: bool| {
        let pedal = if down {
            vec![(ms(0), PianoPedal::DOWN)]
        } else {
            vec![]
        };
        let track = Track::new(piano(), Style::Single, vec![note(60, 0, 3000)]).pedal(pedal);
        session.plan(&track).unwrap().clips()[0].clone()
    };
    // How loud the string of D♯4 is late in the note, `off` cents from where
    // it is in equal temperament at 440 Hz.
    let loud = |session: &Session, off: f64| {
        let clip = clip(session, true);
        let samples = session
            .renderer()
            .render(clip.sound().unwrap())
            .unwrap()
            .samples;
        let late = &samples[48_000..96_000];
        let hz = crate::pitch::hz_of(63.0 + off / 100.0);
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &sample) in late.iter().enumerate() {
            let turn = 2.0 * core::f64::consts::PI * i as f64 / 48_000.0;
            let sample = f64::from(sample) * (1.0 - turn.cos());
            re += sample * (turn * hz).cos();
            im += sample * (turn * hz).sin();
        }
        re.hypot(im)
    };
    let mut ids = vec![clip(&session(), true).id().as_str().to_owned()];
    assert!(ids[0].starts_with("k1-piano_pedal-r"), "{}", ids[0]);
    for (session, off) in [
        (session().a4(432.0), -31.77),
        (session().tuning(meantone), 20.5),
    ] {
        assert!(loud(&session, off) > 3.0 * loud(&session, 0.0), "{off}");
        let id = clip(&session, true).id().as_str().to_owned();
        assert!(id.starts_with("k1-piano_pedal_strung"), "{id}");
        ids.push(id);
        let up = clip(&session, false);
        assert!(up.id().as_str().starts_with("k1-piano-r"));
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3);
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
        assert!(id(sound).starts_with(&format!("k1-{name}-r7-")), "{name}");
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

/// A cello's bow is shaped by its length and leaves the string where its note
/// ends, in a track as alone; its clip rings out by itself.
#[test]
fn bows_a_note_as_long_as_it_is_held() {
    let cello = || Instrument::Cello(crate::Cello::default());
    let plan = |length, end| {
        let track = Track::new(cello(), Style::Single, vec![note(50, 0, length)]).seed(3);
        at_once().plan(&track.note_end(end)).unwrap()
    };
    for length in [100, 700, 2000] {
        let plan = plan(length, NoteEnd::Release);
        let (clip, p) = (&plan.clips()[0], &plan.placements()[0]);
        let mut renderer = at_once().renderer();
        let Some(Sound::Note(planned)) = clip.sound() else {
            panic!("a note")
        };
        let alone = Note::new(cello(), planned.hz, ms(length)).seed(planned.seed);
        let alone = renderer.render(&Sound::Note(alone)).unwrap().samples;
        assert!(
            renderer.render_clip(clip).unwrap().samples == alone,
            "{length}"
        );
        assert_eq!((p.count, p.fade_out), (alone.len(), 0), "{length}");
    }
    let faded = plan(700, NoteEnd::Fade);
    let p = &faded.placements()[0];
    let samples = |length| samples_for(ms(length), 48_000) as usize;
    assert_eq!((p.count, p.fade_out), (samples(700), samples(50)));
    assert_eq!(faded.clips()[0].samples(), samples(1300));
    let id = |length| plan(length, NoteEnd::Release).clips()[0].id().clone();
    assert_ne!(id(700), id(2000));
}

#[test]
fn keeps_one_clip_per_sound_as_long_as_its_longest_use() {
    let notes = vec![note(60, 1000, 700), note(60, 0, 300), note(62, 500, 200)];
    let harp = Instrument::Harp(Harp::default());
    let plan = at_once()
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
    // Each sound its own seed: every pluck is a clip of its own.
    let varied = Track::new(harp, Style::Strums, notes.clone())
        .variation(Variation::PerSound)
        .note_end(NoteEnd::Fade);
    assert_eq!(at_once().plan(&varied).unwrap().clips().len(), 3);
    let strums = |events: Vec<Event>, seed| {
        at_once()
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
        "k1-voice_male_ap300000_pa-r11-48000-line-407b800000000000_500000_r350000-s0"
    );
}

#[test]
fn ids_an_emphasis_only_where_there_is_one() {
    let hz = vec![220.0, 440.0];
    let id = |sound| Clip::new(sound, 48_000).id().as_str().to_owned();
    let note = |emphasis| Note::new(guitar(), 440.0, ms(500)).emphasis(emphasis);
    let plain = "k1-guitar_flat_top-r9-48000-n-407b800000000000-s0";
    assert_eq!(id(Sound::Note(note(0.0))), plain);
    assert_eq!(id(Sound::Note(note(-0.0))), plain);
    assert_eq!(
        id(Sound::Note(note(0.5))),
        "k1-guitar_flat_top-r9-48000-n-407b800000000000-e3fe0000000000000-s0"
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
