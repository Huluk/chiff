//! The sounds compared. A name stands for one sound for good: a case that
//! is to sound otherwise gets another name, or the comparison takes the
//! change for one of the model.

use chiff::{
    Accent, Cello, CelloTechnique, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, Direction,
    Event, Flute, FluteKind, FluteSound, Guitar, GuitarAttack, GuitarKind, Harp, HarpKind,
    Harpsichord, HarpsichordRegistration, HarpsichordStop, Hit, Instrument, Join, Metronome,
    Micros, Note, Onset, Organ, OrganTouch, PalmMute, Phone, Piano, PianoKind, PianoPedal, Pitch,
    PlainTone, Registration, Singer, Sound, Spread, Strength, Style, Swell, Track, TrackNote,
    Voice, VoiceBlend, VoiceType, Vowel, VowelSet,
};

/// What a case renders.
pub enum Played {
    Sound(Sound),
    Track(Track),
}

/// A sound to render at `rate`.
pub struct Case {
    pub name: String,
    pub played: Played,
    pub rate: u32,
}

fn case(name: impl Into<String>, sound: Sound) -> Case {
    Case {
        name: name.into(),
        played: Played::Sound(sound),
        rate: 44_100,
    }
}

fn track(name: impl Into<String>, track: Track) -> Case {
    Case {
        name: name.into(),
        played: Played::Track(track),
        rate: 44_100,
    }
}

/// `notes`, each a key, its length in ms and its join, one after another; a rest
/// where the key is 0.
fn melody(instrument: Instrument, notes: &[(u8, i64, Join)]) -> Track {
    let mut at = Micros(0);
    let mut events = Vec::new();
    for &(key, length, join) in notes {
        let start = at;
        at.0 += ms(length).0;
        if key > 0 {
            let note = TrackNote::new(Pitch::Key(key), start, ms(length));
            events.push(Event::Note(note.join(join)));
        }
    }
    Track::new(instrument, Style::Melody, events)
}

fn at(rate: u32, case: Case) -> Case {
    Case { rate, ..case }
}

/// The pitch of a MIDI note, from a table of one octave, so that every
/// platform asks for the same pitch bit for bit.
fn hz(midi: u8) -> f64 {
    const C4: [f64; 12] = [
        261.63, 277.18, 293.66, 311.13, 329.63, 349.23, 369.99, 392.0, 415.3, 440.0, 466.16, 493.88,
    ];
    let octave = i32::from(midi / 12) - 5;
    C4[usize::from(midi % 12)] * 2f64.powi(octave)
}

fn ms(ms: i64) -> Micros {
    Micros::from_millis(ms)
}

fn note(instrument: Instrument, midi: u8, length: i64) -> Note {
    Note::new(instrument, hz(midi), ms(length))
}

fn chord(instrument: Instrument, midis: &[u8]) -> Chord {
    Chord::new(instrument, midis.iter().map(|&m| hz(m)).collect(), ms(1200))
}

/// `instrument` over the notes `from..=to`, a major third apart, each with
/// a seed of its own.
fn compass(cases: &mut Vec<Case>, name: &str, instrument: &Instrument, from: u8, to: u8) {
    cases.extend((from..=to).step_by(4).map(|midi| {
        let note = note(instrument.clone(), midi, 800).seed(u64::from(midi));
        case(format!("{name}-{midi}"), Sound::Note(note))
    }));
}

/// A melody with a repeated note, a leap, a rest and every join.
fn line(instrument: Instrument, midi: u8) -> Track {
    let notes = [
        (midi, 300, Join::Auto),
        (midi, 250, Join::Auto),
        (midi + 7, 300, Join::Slur),
        (0, 100, Join::Auto),
        (midi + 4, 300, Join::Onset(Onset::Natural)),
        (midi + 2, 400, Join::Auto),
    ];
    melody(instrument, &notes).seed(5)
}

pub fn cases() -> Vec<Case> {
    let plain = Instrument::PlainTone(PlainTone::default());
    let piano = Instrument::Piano(Piano::default());
    let upright = Instrument::Piano(Piano::default().kind(PianoKind::Upright));
    let harpsichord = Instrument::Harpsichord(Harpsichord::default());
    let drawn = |stops: &[HarpsichordStop]| {
        let registration = HarpsichordRegistration::new(stops);
        Instrument::Harpsichord(Harpsichord::default().registration(registration))
    };
    let harp = Instrument::Harp(Harp::default());
    let folk_harp = Instrument::Harp(Harp::default().kind(HarpKind::Folk));
    let pizzicato = Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato));
    let guitar = |kind, attack| Instrument::Guitar(Guitar::default().kind(kind).attack(attack));
    let steel = Instrument::Guitar(Guitar::default());
    let nylon = Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical));
    let arch_top = Instrument::Guitar(Guitar::default().kind(GuitarKind::ArchTop));
    let flute = Instrument::Flute(Flute::default());
    let clarinet = Instrument::Clarinet(Clarinet::default());
    let organ = |registration| Instrument::Organ(Organ::default().registration(registration));
    let voice = |singer, phone: Phone| Instrument::Voice(Voice::new(singer).phone(phone));

    let mut cases = Vec::new();

    compass(&mut cases, "plain", &plain, 36, 88);
    compass(&mut cases, "piano", &piano, 24, 104);
    compass(&mut cases, "upright", &upright, 24, 104);
    compass(&mut cases, "harpsichord", &harpsichord, 32, 88);
    compass(&mut cases, "harp", &harp, 28, 96);
    compass(&mut cases, "folk-harp", &folk_harp, 36, 92);
    compass(&mut cases, "pizzicato", &pizzicato, 36, 80);
    compass(&mut cases, "steel", &steel, 40, 80);
    compass(&mut cases, "nylon", &nylon, 40, 80);
    compass(&mut cases, "arch-top", &arch_top, 40, 80);
    compass(&mut cases, "flute", &flute, 48, 96);
    compass(&mut cases, "clarinet", &clarinet, 38, 90);
    compass(
        &mut cases,
        "organ-light",
        &organ(Registration::LIGHT),
        36,
        84,
    );

    for (name, stops) in [
        ("back", &[HarpsichordStop::Back8][..]),
        ("front", &[HarpsichordStop::Front8]),
        ("four", &[HarpsichordStop::Choir4]),
        ("lute", &[HarpsichordStop::Lute8]),
        ("all", HarpsichordStop::ALL),
    ] {
        for midi in [36, 60, 84] {
            let played = note(drawn(stops), midi, 1000).seed(3);
            let name = format!("harpsichord-{name}-{midi}");
            cases.push(case(name, Sound::Note(played)));
        }
    }

    // What a key let go leaves.
    for (name, instrument) in [
        ("harpsichord", &harpsichord),
        ("harpsichord-lute", &drawn(&[HarpsichordStop::Lute8])),
        ("piano", &piano),
        ("upright", &upright),
        ("steel", &steel),
        ("nylon", &nylon),
        ("arch-top", &arch_top),
        ("harp", &harp),
        ("folk-harp", &folk_harp),
        ("pizzicato", &pizzicato),
    ] {
        for midi in [36, 60, 76] {
            let held = note(instrument.clone(), midi, 400);
            cases.push(case(format!("{name}-release-{midi}"), Sound::Release(held)));
        }
    }
    for midi in [36, 60, 76] {
        let held = note(piano.clone(), midi, 400).pedal(PianoPedal::DOWN);
        let name = format!("piano-pedal-release-{midi}");
        cases.push(case(name, Sound::Release(held)));
    }

    for (name, instrument) in [
        ("steel", steel.clone()),
        ("nylon", nylon.clone()),
        ("arch-top", arch_top.clone()),
        (
            "steel-finger",
            guitar(GuitarKind::FlatTop, GuitarAttack::Finger),
        ),
        (
            "nylon-pick",
            guitar(GuitarKind::Classical, GuitarAttack::Pick),
        ),
    ] {
        let strum = chord(instrument, &[40, 47, 52, 56, 59, 64]);
        cases.push(case(format!("{name}-chord"), Sound::Chord(strum)));
    }
    let pick = guitar(GuitarKind::FlatTop, GuitarAttack::Pick);
    cases.push(case("steel-pick", Sound::Note(note(pick, 57, 1000))));
    for midi in [40, 52, 64] {
        let pick = guitar(GuitarKind::FlatTop, GuitarAttack::Pick);
        let muted = note(pick, midi, 600).palm_mute(PalmMute::USUAL);
        cases.push(case(format!("steel-muted-{midi}"), Sound::Note(muted)));
    }
    let pick = guitar(GuitarKind::FlatTop, GuitarAttack::Pick);
    let muted = chord(pick, &[40, 47, 52]).palm_mute(PalmMute::FIRM);
    cases.push(case("steel-muted-chord", Sound::Chord(muted)));
    for midi in [28, 60, 84] {
        let ringing = note(piano.clone(), midi, 1000).pedal(PianoPedal::DOWN);
        cases.push(case(format!("piano-pedal-{midi}"), Sound::Note(ringing)));
        let brushed = note(piano.clone(), midi, 1000).pedal(PianoPedal::percent(50));
        cases.push(case(
            format!("piano-half-pedal-{midi}"),
            Sound::Note(brushed),
        ));
    }
    for (name, instrument) in [
        ("piano", &piano),
        ("steel", &steel),
        ("nylon", &nylon),
        ("arch-top", &arch_top),
        ("harp", &harp),
        ("folk-harp", &folk_harp),
        ("pizzicato", &pizzicato),
    ] {
        for (how, emphasis) in [("gentle", -1.0), ("strong", 1.0)] {
            let plucked = note(instrument.clone(), 52, 800).emphasis(emphasis).seed(4);
            cases.push(case(format!("{name}-{how}"), Sound::Note(plucked)));
        }
    }
    for (name, instrument) in [
        ("piano", piano.clone()),
        ("harpsichord", harpsichord.clone()),
        ("organ", organ(Registration::LIGHT)),
    ] {
        let struck = chord(instrument, &[48, 55, 64, 71]).seed(3);
        cases.push(case(format!("{name}-chord"), Sound::Chord(struck)));
    }
    for (name, instrument) in [
        ("steel", &steel),
        ("harp", &harp),
        ("folk-harp", &folk_harp),
        ("pizzicato", &pizzicato),
    ] {
        let four = || chord(instrument.clone(), &[48, 52, 55, 59]).seed(3);
        let offsets = [0, 90, 30, 60].map(ms).to_vec();
        for (how, chord) in [
            ("rising", four()),
            ("falling", four().direction(Direction::Falling)),
            ("accent", four().accent(Accent::new(2, 6.0))),
            ("offsets", four().spread(Spread::Offsets(offsets))),
        ] {
            cases.push(case(format!("{name}-{how}"), Sound::Chord(chord)));
        }
    }

    for (name, kind, midi) in [
        ("bass", FluteKind::Bass, 55),
        ("alto", FluteKind::Alto, 62),
        ("concert", FluteKind::Concert, 81),
        ("piccolo", FluteKind::Piccolo, 93),
    ] {
        let only = Instrument::Flute(Flute::default().sound(FluteSound::Only(kind)));
        let note = note(only, midi, 1000);
        cases.push(case(format!("flute-{name}"), Sound::Note(note.clone())));
        for (how, emphasis) in [("gentle", -1.0), ("strong", 1.0)] {
            let blown = Sound::Note(note.clone().emphasis(emphasis));
            cases.push(case(format!("flute-{name}-{how}"), blown));
        }
    }
    for (name, kind, midi) in [
        ("bass", ClarinetKind::Bass, 45),
        ("b-flat", ClarinetKind::BFlat, 69),
    ] {
        let only = Instrument::Clarinet(Clarinet::default().sound(ClarinetSound::Only(kind)));
        let line = line(only.clone(), midi);
        cases.push(track(format!("clarinet-{name}-melody"), line));
        let note = note(only, midi, 1000);
        cases.push(case(format!("clarinet-{name}"), Sound::Note(note.clone())));
        for (how, emphasis) in [("gentle", -1.0), ("strong", 1.0)] {
            let blown = Sound::Note(note.clone().emphasis(emphasis));
            cases.push(case(format!("clarinet-{name}-{how}"), blown));
        }
    }
    let straight = Instrument::Flute(Flute::default().vibrato(0.0));
    cases.push(case(
        "flute-straight",
        Sound::Note(note(straight, 69, 1000)),
    ));
    let tongued = Onset::Tongued {
        attack_fraction: 0.3,
    };
    for (name, instrument) in [("flute", &flute), ("clarinet", &clarinet)] {
        let tongued = note(instrument.clone(), 69, 800).onset(tongued);
        cases.push(case(format!("{name}-tongued"), Sound::Note(tongued)));
        cases.push(track(
            format!("{name}-melody"),
            line(instrument.clone(), 67),
        ));
    }

    for (name, registration) in [
        ("soft", Registration::SOFT),
        ("bright", Registration::BRIGHT),
        ("plenum", Registration::PLENUM),
        ("flutes", Registration::FLUTES),
        ("full", Registration::FULL),
        ("krummhorn", Registration::KRUMMHORN),
        ("trumpet", Registration::TRUMPET),
        ("oboe", Registration::OBOE),
    ] {
        for midi in [36, 60, 79] {
            let sound = Sound::Note(note(organ(registration), midi, 800));
            cases.push(case(format!("organ-{name}-{midi}"), sound));
        }
    }
    for (name, instrument) in [
        ("steel", &steel),
        ("nylon", &nylon),
        ("arch-top", &arch_top),
    ] {
        let slurs = [0, 2, 3, 2, 0].into_iter().enumerate().map(|(i, up)| {
            let join = if i == 0 { Join::Auto } else { Join::Slur };
            (45 + up, 250, join)
        });
        let slurs: Vec<_> = slurs.collect();
        for (how, played) in [
            ("melody", line(instrument.clone(), 57)),
            ("melody-slurs", melody(instrument.clone(), &slurs)),
        ] {
            cases.push(track(format!("{name}-{how}"), played));
        }
    }

    let detached = Organ::default()
        .registration(Registration::LIGHT)
        .touch(OrganTouch::Detached);
    for (name, instrument) in [
        ("organ-melody", organ(Registration::LIGHT)),
        ("organ-melody-detached", Instrument::Organ(detached)),
    ] {
        let notes = [60, 64, 64, 67].map(|midi| (midi, 400, Join::Auto));
        cases.push(track(name, melody(instrument, &notes)));
    }
    let notes = [60, 64, 64, 67].map(|midi| (midi, 400, Join::Auto));
    let mut closed = melody(organ(Registration::LIGHT), &notes);
    for event in &mut closed.events {
        if let Event::Note(note) = event {
            note.swell = Swell::CLOSED;
        }
    }
    cases.push(track("organ-melody-swell-closed", closed));

    let phones = [
        ("a", Phone::Vowel(Vowel::A)),
        ("e", Phone::Vowel(Vowel::E)),
        ("i", Phone::Vowel(Vowel::I)),
        ("o", Phone::Vowel(Vowel::O)),
        ("u", Phone::Vowel(Vowel::U)),
        ("hum", Phone::Hum),
    ];
    for (name, singer, midis) in [
        ("male", Singer::male(), [43, 52, 62]),
        ("female", Singer::female(), [55, 67, 77]),
    ] {
        for (vowel, phone) in phones {
            for midi in midis {
                let note = note(voice(singer.clone(), phone), midi, 800).seed(u64::from(midi));
                cases.push(case(format!("{name}-{vowel}-{midi}"), Sound::Note(note)));
            }
        }
        let midi = midis[1];
        let sung = |voice: Voice| Sound::Note(note(Instrument::Voice(voice), midi, 800).seed(9));
        let new = || Voice::new(singer.clone());
        for (how, voice) in [
            ("classical", new().vowel_set(VowelSet::Classical)),
            ("straight", new().vibrato(0.0)),
            ("lead", new().blend(VoiceBlend::Lead)),
            ("among", new().blend(VoiceBlend::Among)),
            ("persona", Voice::new(singer.clone().persona(4))),
        ] {
            cases.push(case(format!("{name}-{how}"), sung(voice)));
        }
        let notes = [0, 5, 0].map(|up| (midi + up, 400, Join::Auto));
        let mut sung = melody(Instrument::Voice(new()), &notes).seed(2);
        for (event, vowel) in sung.events.iter_mut().zip([Vowel::A, Vowel::O, Vowel::I]) {
            if let Event::Note(note) = event {
                note.phone = Some(vowel.into());
            }
        }
        cases.push(track(format!("{name}-melody"), sung));
    }
    let tenor = voice(VoiceType::Tenor.singer(), Phone::Vowel(Vowel::E));
    cases.push(case("tenor", Sound::Note(note(tenor, 60, 800))));

    for (name, instrument) in [
        ("claves", Instrument::Claves(Claves::default())),
        ("metronome", Instrument::Metronome(Metronome::default())),
    ] {
        for (how, strength) in [("plain", Strength::Plain), ("accented", Strength::Accented)] {
            let hit = Hit::new(instrument.clone()).strength(strength).seed(7);
            cases.push(case(format!("{name}-{how}"), Sound::Hit(hit)));
        }
    }

    // Other rates, and notes long enough for a rounding error to grow.
    for (name, instrument, midi) in [
        ("plain", &plain, 69),
        ("piano", &piano, 60),
        ("harpsichord", &harpsichord, 60),
        ("harp", &harp, 60),
        ("steel", &steel, 57),
        ("flute", &flute, 74),
        ("clarinet", &clarinet, 60),
        ("organ", &organ(Registration::BRIGHT), 60),
        ("male", &voice(Singer::male(), Phone::Vowel(Vowel::A)), 52),
    ] {
        for rate in [22_050, 48_000] {
            let sound = Sound::Note(note(instrument.clone(), midi, 800));
            cases.push(at(rate, case(format!("{name}-at-{rate}"), sound)));
        }
        let sound = Sound::Note(note(instrument.clone(), midi, 20_000));
        cases.push(at(22_050, case(format!("{name}-long"), sound)));
    }

    // Rates below twice what a body or a jack sounds up to.
    for rate in [8_000, 11_025] {
        let sound = Sound::Note(note(folk_harp.clone(), 60, 800));
        cases.push(at(rate, case(format!("folk-harp-60-at-{rate}"), sound)));
        let sound = Sound::Release(note(harpsichord.clone(), 60, 800));
        let name = format!("harpsichord-60-release-at-{rate}");
        cases.push(at(rate, case(name, sound)));
    }
    cases
}
