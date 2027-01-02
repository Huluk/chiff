//! The performance rules: a track's events into clips and placements.

use core::cell::RefCell;
use std::collections::BTreeMap;

use crate::error::Error;
use crate::instrument::harp::roll;
use crate::instrument::{
    Capability, Closing, Guitar, Instrument, InstrumentKind, PalmMute, Phone, cello, guitar, voice,
};
use crate::plan::accent;
use crate::plan::bowed;
use crate::plan::clip::{Clip, ClipId, uses_seed};
use crate::plan::harmony::{self, HarmonyNote, Leading};
use crate::plan::in_step;
use crate::plan::melody::{self, LetGo, MelodyEvent, Placed};
use crate::plan::pedal;
use crate::plan::placement::{GoesOn, Placement, Skip, TrackFade};
use crate::plan::release;
use crate::plan::slurred::{self, Unslurred};
use crate::plan::together;
use crate::plan::track::{
    Event, Hand, Lead, NoteEnd, OnBeat, Pitch, Style, Track, TrackChord, Variation,
};
use crate::plan::{Plan, Session};
use crate::random::hash;
use crate::renderer::{
    MAX_NOTE, Renderer, check_emphases, check_length, check_palm, check_swell, check_vibrato,
};
use crate::signal::from_db;
use crate::sound::{
    Chord, Direction, Hit, Join, MAX_BOOST_DB, Note, Onset, Sound, Spread, pitch_order,
};
use crate::synth::run;
use crate::time::{Micros, sample_at, samples_for};

/// How long a note held for its length fades out where it ends: as a key
/// let go on an instrument of several notes at once (Tontreffer's
/// `legatoRelease`), else as a note of a melody ends (`sequenceRelease`).
pub(crate) fn release(kind: InstrumentKind) -> Micros {
    match kind {
        InstrumentKind::Piano
        | InstrumentKind::Harp
        | InstrumentKind::Harpsichord
        | InstrumentKind::Guitar
        | InstrumentKind::PluckedCello
        | InstrumentKind::Organ => Micros(80_000),
        _ => Micros(50_000),
    }
}

/// How long before a repeat of its pitch, `apart` after its start, a note of `kind`
/// stops, so that the repeat is heard struck again (Tontreffer's `repeatAttackGap`); at
/// most a quarter of `apart` where that is short. Where it `lets_go` with a release of its
/// own a harpsichord's, a piano's, a guitar's or a plucked cello's stops later: its damper or finger needs to
/// touch the string only for a moment, the stroke is plain to hear, and a longer silence is
/// a hole in the line. By judgement, after the owner heard one on the harpsichord before a
/// note repeated after 0.18 s, and chose the same for the piano and the guitar.
pub(crate) fn repeat_gap(kind: InstrumentKind, lets_go: bool, apart: Micros) -> Micros {
    let gap = match kind {
        InstrumentKind::Harpsichord
        | InstrumentKind::Piano
        | InstrumentKind::Guitar
        | InstrumentKind::PluckedCello
            if lets_go =>
        {
            20_000
        }
        _ => 50_000,
    };
    Micros(if apart.0 > 2 * gap { gap } else { apart.0 / 4 })
}

/// How long a stroke fades out where it ends, right into the next
/// stroke's attack, so that attacks never stack (Tontreffer's strums).
const STROKE_FADE: Micros = Micros(40_000);

/// How long the track's fade-out takes (Tontreffer's `trackFadeOut`).
const TRACK_FADE: Micros = Micros(2_000_000);

/// How long past a note's end a clip is rendered: as long as the
/// instrument's own fade-out at the end of a render, or longer.
pub(crate) fn coda(kind: InstrumentKind) -> Micros {
    match kind {
        InstrumentKind::PlainTone => Micros(20_000),
        InstrumentKind::Piano | InstrumentKind::Guitar | InstrumentKind::PluckedCello => {
            Micros(200_000)
        }
        InstrumentKind::Cello => cello::RELEASE,
        _ => run::CODA,
    }
}

/// How long before a track's 0 its sounds may start while it is planned: a whole
/// second, so that every sample of the plan is moved by the same number. What
/// none of it takes is taken off again.
pub(crate) const LEAD: Micros = Micros(1_000_000);

/// The shortest a clip is rendered for: from this length on, renders of
/// one id agree up to the shorter one's coda (the harp's measured
/// length; the others' is shorter).
pub(crate) const MIN_CLIP: Micros = Micros(580_000);

/// How long a clip is rendered for a note held `held`: past it by the
/// coda, so that the clip sounds unfaded to where the note is cut, at
/// least [`MIN_CLIP`] (but on the plain tone, the clarinet and the
/// organ, whose level is that of the note held longer whatever the render),
/// at most [`MAX_NOTE`].
pub(crate) fn render_length(kind: InstrumentKind, held: Micros) -> Micros {
    let length = held.0.saturating_add(coda(kind).0);
    let length = match kind {
        InstrumentKind::PlainTone | InstrumentKind::Clarinet | InstrumentKind::Organ => length,
        _ => length.max(MIN_CLIP.0),
    };
    Micros(length.min(MAX_NOTE.0))
}

/// One sound of a track as planned, before its clip is found: written from
/// `start` for `held`, it begins `ahead` of that, to be heard on time.
struct Sounding {
    sound: Sound,
    start: Micros,
    ahead: Micros,
    held: Micros,
    gain: f64,
    fade: Micros,
    /// Its written key; none for a stroke.
    key: Option<u8>,
    /// Which strings of a guitar's stroke, a bit each, where not all of them.
    strings: Option<u8>,
}

impl Sounding {
    /// Starts it where it begins.
    fn begun(self) -> Sounding {
        Sounding {
            start: Micros(self.start.0 - self.ahead.0),
            held: Micros(self.held.0.saturating_add(self.ahead.0)),
            ..self
        }
    }
}

/// Stops each of `strokes`, in order, that ends by the start of the next where that
/// begins, but keeps half of it.
fn make_way(strokes: &mut [Sounding]) {
    for k in 1..strokes.len() {
        let begins = strokes[k].start.0 - strokes[k].ahead.0;
        let next = strokes[k].start.0;
        let stroke = &mut strokes[k - 1];
        if stroke.start.0.saturating_add(stroke.held.0) <= next {
            let held = (begins - stroke.start.0).max(stroke.held.0 / 2);
            stroke.held = stroke.held.min(Micros(held));
        }
    }
}

/// A stroke of [`ringing`], begun: when, when it is written and until when, and
/// the Hz of its notes with the string of each, and the palm on them.
struct Struck {
    begins: i64,
    written: i64,
    ends: i64,
    notes: Vec<(f64, usize)>,
    palm: PalmMute,
}

impl Struck {
    fn of(stroke: &Sounding, guitar: &Guitar) -> Struck {
        let notes = match &stroke.sound {
            Sound::Chord(chord) => {
                let on = guitar::strings_at(guitar, &chord.hz);
                chord.hz.iter().copied().zip(on).collect()
            }
            _ => Vec::new(),
        };
        let begins = stroke.start.0;
        Struck {
            begins,
            written: begins + stroke.ahead.0,
            ends: begins.saturating_add(stroke.held.0),
            notes,
            palm: stroke.sound.palm_mute(),
        }
    }

    /// Whether it silences the note at `hz` on `string` of a stroke under `palm`:
    /// it strikes that string, or plays that very pitch, then on the same string
    /// though it was taken for another; or its palm comes down on all of them.
    fn silences(&self, (hz, string): (f64, usize), palm: PalmMute) -> bool {
        let comes_down = !self.notes.is_empty() && self.palm.firmness() > palm.firmness();
        comes_down || self.notes.iter().any(|&(h, s)| s == string || h == hz)
    }
}

/// The begun `strokes` of `guitar`, each string ringing until it is struck again
/// or the stroke ends, there as [`make_way`] has it: a stroke whose strings stop
/// at different times as one part for each. With `lets_go` none keeps half of
/// itself.
fn ringing(mut strokes: Vec<Sounding>, guitar: &Guitar, lets_go: bool) -> Vec<Sounding> {
    strokes.sort_by_key(|s| s.start);
    let struck: Vec<Struck> = strokes.iter().map(|s| Struck::of(s, guitar)).collect();
    let mut out = Vec::with_capacity(strokes.len());
    for (k, stroke) in strokes.into_iter().enumerate() {
        let own = &struck[k];
        let half = own.written.saturating_add((own.ends - own.written) / 2);
        // Until when each string sounds, the lowest first.
        let mut until = [None; 6];
        for &(_, string) in &own.notes {
            until[string] = Some(own.ends);
        }
        for next in struck[k + 1..].iter().filter(|n| n.begins > own.begins) {
            if until.iter().flatten().all(|&end| end <= next.begins) {
                break;
            }
            // Where it is written to end by the next, it makes way for it.
            let ends = own.ends <= next.written;
            let stops = if ends && !lets_go {
                next.begins.max(half)
            } else {
                next.begins
            };
            for &note in &own.notes {
                if (ends || next.silences(note, own.palm))
                    && let Some(end) = &mut until[note.1]
                {
                    *end = stops.min(*end);
                }
            }
        }
        let mut parts: BTreeMap<i64, u8> = BTreeMap::new();
        for (string, end) in until.iter().enumerate() {
            if let Some(end) = end {
                *parts.entry(*end).or_default() |= 1 << string;
            }
        }
        let whole = parts.len() <= 1;
        for (end, strings) in parts {
            out.push(Sounding {
                held: Micros(end - own.begins),
                strings: (!whole).then_some(strings),
                sound: stroke.sound.clone(),
                ..stroke
            });
        }
    }
    out
}

/// How long after they start the notes of a track are heard, each kind of them
/// found once.
pub(crate) struct Heard<'a> {
    renderer: &'a Renderer,
    at_once: bool,
    known: RefCell<BTreeMap<[u64; 6], Micros>>,
}

impl Heard<'_> {
    fn new(renderer: &Renderer, at_once: bool) -> Heard<'_> {
        Heard {
            renderer,
            at_once,
            known: RefCell::default(),
        }
    }

    /// How long after it starts `note`, checked, is heard.
    pub(crate) fn after(&self, note: &Note) -> Micros {
        // One of no length does not sound.
        if self.at_once || note.length.0 <= 0 {
            return Micros(0);
        }
        let share = match note.onset {
            Onset::Natural => 1.0,
            Onset::Tongued { attack_fraction } => attack_fraction,
        };
        let kind = note.instrument.kind();
        // Of the others neither says anything.
        let length = if kind == InstrumentKind::Cello {
            note.length.0
        } else {
            0
        };
        let seed = if kind == InstrumentKind::Voice {
            note.seed
        } else {
            0
        };
        let what = [
            note.hz.to_bits(),
            note.key.map_or(0, |key| u64::from(key) + 1),
            note.emphasis.to_bits(),
            share.to_bits(),
            length as u64,
            seed,
        ];
        let find = || {
            self.renderer
                .attack_point_of(note, false)
                .unwrap_or(Micros(0))
        };
        *self.known.borrow_mut().entry(what).or_insert_with(find)
    }

    /// How long after it starts `chord`, a clip's, is on the beat by `on_beat`: as
    /// its highest, first or last note is heard; where its offsets are given, as its
    /// first is.
    fn on_beat(&self, chord: &Chord, on_beat: OnBeat) -> Micros {
        if self.at_once || chord.length.0 <= 0 {
            return Micros(0);
        }
        // Without its data the organ is refused as it is rendered.
        let heard = self.renderer.attack_points_of(chord).unwrap_or_default();
        let note = match (&chord.spread, on_beat) {
            (Spread::Offsets(offsets), _) => (0..offsets.len()).min_by_key(|&i| offsets[i]),
            (_, OnBeat::Highest) => {
                (0..heard.len()).max_by(|&a, &b| chord.hz[a].total_cmp(&chord.hz[b]))
            }
            (_, OnBeat::First) => (0..heard.len()).min_by_key(|&i| heard[i]),
            (_, OnBeat::Last) => (0..heard.len()).max_by_key(|&i| heard[i]),
        };
        note.and_then(|i| heard.get(i))
            .map_or(Micros(0), |&at| at.min(LEAD))
    }
}

/// `own`, a time written, as played at `tempo_factor`: as Tontreffer's
/// `TrackRequest` times it, to the same bit.
pub(crate) fn as_timed(own: Micros, tempo_factor: f64) -> Micros {
    Micros((own.0 as f64 / tempo_factor).round() as i64)
}

pub(crate) fn plan(session: &Session, track: &Track) -> Result<Plan, Error> {
    let instrument = &session.strung(track.instrument.clone());
    let needs = match track.style {
        Style::Single => Capability::Note,
        Style::Melody => Capability::Melody,
        Style::Harmony(_) => Capability::Harmony,
        Style::Strums => Capability::Strums,
        Style::Hits => Capability::Hit,
    };
    if !instrument.supports(needs) {
        return Err(unsupported(instrument, needs));
    }
    if let Instrument::Voice(sung) = instrument {
        voice::check(sung)?;
    }
    let lined = track.style == Style::Melody;
    // A note alone on a wind starts as a phrase of a melody does: tongued
    // where it is short against its attack, or it would hardly be heard.
    let alone = track.style == Style::Single && instrument.supports(Capability::Tongued);
    let harmonic = matches!(track.style, Style::Harmony(_));
    let strung = instrument.kind() == InstrumentKind::Guitar;
    // One bow on all its strings.
    let together = harmonic && instrument.kind() == InstrumentKind::Cello;
    let factor = track.tempo_factor;
    if harmonic && (!factor.is_finite() || factor <= 0.0) {
        return Err(Error::InvalidTempoFactor {
            tempo_factor: factor,
        });
    }
    let checker = session.renderer();
    let heard = Heard::new(&checker, session.heard_at_once());
    let mut sounding = Vec::new();
    let mut melody = Vec::new();
    let mut voiced = Vec::new();
    for (at, event) in track.events.iter().enumerate() {
        if track.style == Style::Single && at > 0 {
            return Err(Error::InvalidEvent { at });
        }
        if matches!(event, Event::Hit(_)) != (track.style == Style::Hits) {
            return Err(Error::InvalidEvent { at });
        }
        let (start, gain_db, weight) = match event {
            Event::Hit(hit) => (hit.start, hit.gain_db, None),
            Event::Note(note) => (note.start, note.gain_db, note.weight),
            Event::Chord(_) if lined => {
                return Err(Error::InvalidEvent { at });
            }
            Event::Chord(chord) => (chord.start, chord.gain_db, chord.weight),
        };
        if start.0 < 0 || start.0 > i64::MAX - LEAD.0 {
            return Err(Error::InvalidStart { start, at });
        }
        check_gain(gain_db, Some(at))?;
        let written_at = start;
        let start = led(start);
        if let Some(weight) = weight.filter(|w| !(0.0..=1.0).contains(w)) {
            return Err(Error::InvalidWeight { weight, at });
        }
        let seed = |pitches: &[Pitch]| match track.variation {
            _ if !uses_seed(instrument.kind()) => 0,
            Variation::Same => track.seed,
            Variation::PerSound => sound_seed(track.seed, written_at, pitches),
        };
        let gain = from_db(gain_db);
        let fade = match track.style {
            Style::Strums => STROKE_FADE,
            _ => release(instrument.kind()),
        };
        match event {
            Event::Hit(hit) => sounding.push(Sounding {
                ahead: Hit::attack_point_of(instrument)?,
                sound: Sound::Hit(
                    Hit::new(instrument.clone())
                        .strength(hit.strength)
                        .seed(seed(&[])),
                ),
                start,
                held: Hit::length_of(instrument)?,
                gain,
                fade,
                key: None,
                strings: None,
            }),
            Event::Note(note) => {
                let hz = session.hz(note.pitch, at)?;
                // Whether there is a note before it is seen once all are known.
                let slurs = (lined || together) && instrument.supports(Capability::Slur)
                    || harmonic && strung;
                let joined = match note.join {
                    Join::Slur if slurs => Ok(Onset::Natural),
                    join => onset(instrument, join),
                };
                let onset = *joined.as_ref().unwrap_or(&Onset::Natural);
                let seed = seed(&[note.pitch]);
                let phone = own_phone(instrument, note.phone);
                let singing = with_phone(instrument, phone, lined, at);
                let player = singing.as_ref().unwrap_or(instrument);
                let sound = if track.style == Style::Strums {
                    stroke(
                        instrument,
                        &TrackChord::new(vec![note.pitch], start, note.length)
                            .emphasis(vec![note.emphasis])
                            .palm_mute(note.palm_mute)
                            .swell(note.swell),
                        vec![hz],
                        seed,
                    )
                } else {
                    let played = Note::new(player.clone(), hz, note.length)
                        .seed(seed)
                        .onset(onset)
                        .emphasis(note.emphasis)
                        .palm_mute(note.palm_mute)
                        .swell(note.swell);
                    Sound::Note(keyed(played, note.pitch))
                };
                checker.check_event(&sound).map_err(|e| at_event(e, at))?;
                singing?;
                joined?;
                if harmonic {
                    voiced.push(HarmonyNote {
                        at,
                        hz,
                        written_hz: session.hz(note.ornaments.unwrap_or(note.pitch), at)?,
                        key: key_of(note.pitch),
                        start,
                        length: note.length,
                        weight,
                        loud_as: note.loud_as.or(weight),
                        gain,
                        hand: note.hand,
                        join: note.join,
                        seed,
                        emphasis: note.emphasis,
                        palm: note.palm_mute,
                        swell: note.swell,
                        goes_on: note.goes_on,
                        counts_as: note.stands_for.unwrap_or(note.length),
                    });
                    continue;
                }
                if lined || (alone && note.join == Join::Auto) {
                    melody.push(MelodyEvent {
                        at,
                        hz,
                        written: session.hz(note.ornaments.unwrap_or(note.pitch), at)?,
                        key: key_of(note.pitch),
                        start,
                        length: note.length,
                        join: note.join,
                        phone,
                        seed,
                        emphasis: note.emphasis,
                        palm: note.palm_mute,
                        swell: note.swell,
                        goes_on: note.goes_on,
                        counts_as: note.stands_for.unwrap_or(note.length),
                        gain,
                        accent: note
                            .loud_as
                            .or(weight)
                            .map_or(1.0, |w| accent::gain(instrument.kind(), w)),
                        weight,
                    });
                    continue;
                }
                sounding.push(Sounding {
                    ahead: match &sound {
                        Sound::Note(note) => heard.after(note),
                        Sound::Chord(chord) => heard.on_beat(chord, OnBeat::Highest),
                        _ => Micros(0),
                    },
                    sound,
                    start,
                    held: note.length,
                    gain,
                    fade,
                    key: match track.style {
                        Style::Strums => Some(0),
                        _ => Some(key_of(note.pitch)),
                    },
                    strings: None,
                });
            }
            Event::Chord(_) if instrument.kind() == InstrumentKind::Voice => {
                return Err(unsupported(instrument, Capability::Chord));
            }
            Event::Chord(chord) => {
                let hz = chord
                    .pitches
                    .iter()
                    .map(|&pitch| session.hz(pitch, at))
                    .collect::<Result<Vec<_>, _>>()?;
                if harmonic {
                    check_emphases(instrument, &chord.emphasis, hz.len())
                        .map_err(|e| at_event(e, at))?;
                    check_palm(instrument, chord.palm_mute)?;
                    check_swell(instrument, chord.swell)?;
                    // A harpist plucks the strings not quite alike, nor at once.
                    let own = roll_seed(track, written_at, &chord.pitches);
                    let order = pitch_order(&hz);
                    let leads =
                        matches!(track.style, Style::Harmony(Lead::Highest | Lead::Given(_)));
                    let levels = roll::levels_db(&chord_powers(leads, hz.len()), own);
                    let highest = order.last().map_or(0.0, |&i| hz[i]);
                    for (i, (&hz, &pitch)) in hz.iter().zip(&chord.pitches).enumerate() {
                        let seed = seed(&[pitch]);
                        let played = Note::new(instrument.clone(), hz, chord.length).seed(seed);
                        let sound = Sound::Note(keyed(played, pitch));
                        checker.check_event(&sound).map_err(|e| at_event(e, at))?;
                        let place = order.iter().position(|&of| of == i).unwrap_or(0);
                        // The highest, which leads, is in time.
                        let late = if hz < highest {
                            roll::late(place, own).min(chord.length.0 / 8)
                        } else {
                            0
                        };
                        voiced.push(HarmonyNote {
                            at,
                            hz,
                            written_hz: hz,
                            key: key_of(pitch),
                            start: Micros(start.0 + late),
                            length: Micros(chord.length.0 - late),
                            weight,
                            loud_as: weight,
                            gain: gain * from_db(levels[place]),
                            hand: Hand::Upper,
                            join: Join::Auto,
                            seed,
                            emphasis: chord.emphasis.get(i).copied().unwrap_or(0.0),
                            palm: chord.palm_mute,
                            swell: chord.swell,
                            goes_on: false,
                            counts_as: chord.length,
                        });
                    }
                    if chord.accent.is_some()
                        || chord.direction != Direction::Rising
                        || chord.spread != Spread::Natural
                        || chord.on_beat != OnBeat::Highest
                    {
                        return Err(unsupported(instrument, Capability::Harmony));
                    }
                    continue;
                }
                let seed = seed(&chord.pitches);
                if instrument.supports(Capability::Chord) {
                    let sound = stroke(instrument, chord, hz, seed);
                    checker.check_event(&sound).map_err(|e| at_event(e, at))?;
                    if chord.pitches.is_empty() {
                        continue;
                    }
                    let ahead = match &sound {
                        Sound::Chord(stroke) => heard.on_beat(stroke, chord.on_beat),
                        _ => Micros(0),
                    };
                    sounding.push(Sounding {
                        ahead,
                        sound,
                        start,
                        held: chord.length,
                        gain,
                        fade,
                        key: match track.style {
                            // One key for all: which strings a guitar's
                            // stroke stops is up to `ringing`.
                            Style::Strums => Some(0),
                            _ => chord.pitches.first().map(|&pitch| key_of(pitch)),
                        },
                        strings: None,
                    });
                } else {
                    let notes = block(&checker, instrument, chord, &hz, seed, at)?;
                    let keys = chord.pitches.iter().map(|&pitch| key_of(pitch));
                    let notes = notes.into_iter().zip(keys);
                    sounding.extend(notes.map(|((offset, share, sound), key)| Sounding {
                        ahead: match &sound {
                            Sound::Note(note) => heard.after(note),
                            _ => Micros(0),
                        },
                        sound,
                        start: Micros(start.0.saturating_add(offset.0)),
                        held: Micros(chord.length.0 - offset.0),
                        gain: share * gain,
                        fade,
                        key: Some(key),
                        strings: None,
                    }));
                }
            }
        }
    }
    let mut melody = melody::in_order(melody)?;
    melody::part_ornaments(&mut melody);
    let unslurred = |e: Unslurred, at: &dyn Fn(usize) -> usize| {
        e.error(unsupported(instrument, Capability::Slur), at)
    };
    let befores = if strung && harmonic {
        slurred::befores(&voiced.iter().map(HarmonyNote::written).collect::<Vec<_>>())
            .map_err(|e| unslurred(e, &|k| voiced[k].at))?
    } else {
        Vec::new()
    };
    if strung && lined {
        let written: Vec<_> = melody.iter().map(MelodyEvent::written_as).collect();
        slurred::befores(&written).map_err(|e| unslurred(e, &|k| melody[k].at))?;
    } else if lined && !melody::reach_slurs(&mut melody) {
        return Err(unsupported(instrument, Capability::Slur));
    }
    if let Instrument::Flute(flute) = instrument {
        check_vibrato(flute.vibrato)?;
    }
    if let Instrument::Cello(cello) = instrument {
        check_vibrato(cello.vibrato)?;
    }
    check_gain(track.gain_db, None)?;
    let track_gain = from_db(track.gain_db);
    sounding.sort_by_key(|s| s.start);
    let strummed = match instrument {
        Instrument::Guitar(guitar) if track.style == Style::Strums => Some(guitar),
        _ => None,
    };
    if track.style == Style::Strums && strummed.is_none() {
        make_way(&mut sounding);
    }
    let mut sounding: Vec<_> = sounding.into_iter().map(Sounding::begun).collect();
    if let Some(guitar) = strummed {
        sounding = ringing(sounding, guitar, track.note_end == NoteEnd::Release);
    }
    let rate = session.sample_rate();
    let fade_out_at = track.fade_out_at.map(|at| led(at.max(Micros(0))));
    let fade_out = fade_out_at.map(|at| TrackFade {
        from: sample_at(at, rate),
        over: sample_at(TRACK_FADE, rate),
    });
    // Where the track ends, in samples and in time.
    let cut = fade_out_at.zip(fade_out).map(|(at, fade)| {
        (
            fade.from + fade.over,
            Micros(at.0.saturating_add(TRACK_FADE.0)),
        )
    });
    let kind = instrument.kind();
    let closing = kind
        .closing()
        .filter(|_| track.note_end == NoteEnd::Release);
    // Released by a clip of its own, or by its placement fading it out for so
    // long after its end.
    let lets_go = closing == Some(Closing::Apart);
    let closing = closing.and_then(Closing::fades).unwrap_or(Micros(0));
    let sections: Vec<Micros> = track.sections.iter().map(|&at| led(at)).collect();
    let mut placed = Vec::new();
    let leading = match &track.style {
        Style::Harmony(Lead::Given(sung)) => Leading {
            lead: true,
            sung: sung
                .iter()
                .map(|&(at, pitch)| (led(at), key_of(pitch)))
                .collect(),
            ..Leading::default()
        },
        Style::Harmony(Lead::None) => Leading::default(),
        Style::Harmony(Lead::Equal) => Leading {
            equal: true,
            ..Leading::default()
        },
        _ => Leading {
            lead: true,
            ..Leading::default()
        },
    };
    if harmonic && !together {
        let setting = harmony::Setting {
            instrument,
            befores: &befores,
            tempo_factor: track.tempo_factor,
            sections: &sections,
            leading: &leading,
            track_gain,
            rate,
            cut,
            lets_go,
            closing,
            heard: &heard,
        };
        placed = harmony::plan(&voiced, &setting);
        placed.sort_by_key(|p| p.placement.at);
    }
    if lined || alone || together {
        let line = bowed::Line {
            closes: closing.0 > 0,
            fade: release(kind),
            track_gain,
            rate,
        };
        let notes = match instrument {
            Instrument::Voice(voice) => {
                melody::sung(voice, &melody, closing.0 > 0, track_gain, rate)?
            }
            // One note alone is level 1's.
            Instrument::Cello(cello) if lined && kind == InstrumentKind::Cello => {
                bowed::bowed(cello, &melody, &line)
            }
            Instrument::Cello(cello) if together => {
                together::bowed(cello, &voiced, &leading, factor, &line)?
            }
            _ => melody::plan(
                instrument, &melody, &sections, closing, lets_go, track_gain, rate, cut, &heard,
            ),
        };
        for mut note in notes {
            let p = &mut note.placement;
            if let Some((end, _)) = cut {
                if p.at >= end {
                    continue;
                }
                p.count = p
                    .count
                    .min(usize::try_from(end - p.at).unwrap_or(usize::MAX));
                p.fade_out = p.fade_out.min(p.count);
                p.glides.retain(|g| g.at < p.count as i64);
            }
            placed.push(note);
        }
        placed.sort_by_key(|p| p.placement.at);
    }
    for s in sounding {
        let at = sample_at(s.start, rate);
        // A voice's note and a hit are as long as they sound, and fade
        // themselves out.
        if kind == InstrumentKind::Voice || matches!(s.sound, Sound::Hit(_)) {
            let left = match cut {
                Some((end, _)) if at >= end => continue,
                Some((end, _)) => usize::try_from(end - at).unwrap_or(usize::MAX),
                None => usize::MAX,
            };
            let held = samples_for(s.held, rate) as usize;
            let clip = Clip::new(closing_itself(s.sound, closing), rate);
            placed.push(Placed {
                then: None,
                let_go: s.key.map(|key| LetGo { key, held }),
                placement: Placement {
                    clip: 0,
                    at,
                    skip: Skip::At(0),
                    count: clip.samples().min(left),
                    gain: s.gain * track_gain,
                    level: 1.0,
                    glides: Vec::new(),
                    fade_out: 0,
                    goes_on: None,
                    release: false,
                },
                clip,
            });
            continue;
        }
        let (held, room) = match cut {
            Some((end, _)) if at >= end => continue,
            Some((_, ends)) => {
                let left = Micros(ends.0 - s.start.0);
                (s.held.min(left), Micros(left.0 - s.held.0.min(left.0)))
            }
            None => (s.held, Micros(i64::MAX)),
        };
        // A note held into the longest clip's coda sounds to the clip's
        // end, faded by its coda alone.
        let capped = held.0.saturating_add(closing.0 + coda(kind).0) > MAX_NOTE.0;
        let written = sample_at(Micros(s.start.0.saturating_add(held.0)), rate) - at;
        let (after, fade) = run::ending(closing, room, s.fade);
        let sounds = Micros(held.0 + after.0);
        let until = sample_at(Micros(s.start.0.saturating_add(sounds.0)), rate) - at;
        let mut count = if capped { u64::MAX } else { until };
        if let Some((end, _)) = cut {
            count = count.min(end - at);
        }
        // Its key is let go at its end even where it sounds past it.
        let let_go = usize::try_from(count.min(written)).unwrap_or(usize::MAX);
        let clip = match (with_length(s.sound, render_length(kind, sounds)), s.strings) {
            (Sound::Chord(chord), Some(strings)) => Clip::strings(chord, strings, rate),
            (sound, _) => Clip::new(sound, rate),
        };
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        let fade_out = if capped {
            0
        } else {
            usize::try_from(sample_at(fade, rate)).unwrap_or(usize::MAX)
        };
        placed.push(Placed {
            clip,
            then: None,
            let_go: s.key.map(|key| LetGo { key, held: let_go }),
            placement: Placement {
                clip: 0,
                at,
                skip: Skip::At(0),
                count,
                gain: s.gain * track_gain,
                level: 1.0,
                glides: Vec::new(),
                fade_out: fade_out.min(count),
                goes_on: None,
                release: false,
            },
        });
    }
    placed.sort_by_key(|p| p.placement.at);
    if let Instrument::Guitar(guitar) = instrument
        && track.style != Style::Strums
        && !session.heard_at_once()
    {
        in_step::pluck(&mut placed, guitar, rate, cut.map(|(end, _)| end));
        placed.sort_by_key(|p| p.placement.at);
    }
    let mut damped = Vec::new();
    if !track.pedal.is_empty() {
        let marks: Vec<_> = (track.pedal.iter())
            .map(|&(at, pedal)| (led(at), pedal))
            .collect();
        (placed, damped) = pedal::held_on(placed, &marks, rate, cut.map(|(end, _)| end));
    }
    let held = placed
        .iter()
        .map(|p| {
            let sounds = p.placement.count;
            let held = p.let_go.map_or(sounds, |let_go| let_go.held.min(sounds));
            p.placement.at + held as u64
        })
        .max()
        .unwrap_or(0);
    if lets_go {
        placed = release::released(placed, &damped, rate, cut.map(|(end, _)| end));
    }
    // Only as much time before 0 as its sounds take.
    let lead = sample_at(LEAD, rate);
    let first = placed.iter().filter(|p| p.placement.count > 0);
    let first = first.map(|p| p.placement.at).min().unwrap_or(lead);
    let unused = first.min(lead);
    for p in &mut placed {
        p.placement.at = p.placement.at.saturating_sub(unused);
    }
    let fade_out = fade_out.map(|fade| TrackFade {
        from: fade.from - unused,
        ..fade
    });
    let plan = gather(rate, placed, held.saturating_sub(unused), fade_out);
    Ok(plan.leading_in(lead - unused))
}

/// `time` of a track while it is planned, [`LEAD`] later.
fn led(time: Micros) -> Micros {
    Micros(time.0.saturating_add(LEAD.0))
}

/// The plan of `placed`, each a clip, the clip it goes on as, if any, and
/// a placement of them (their indices aside), in order: each id one clip,
/// in the order of its first use, rendered as long as its longest use
/// needs.
fn gather(rate: u32, placed: Vec<Placed>, held: u64, fade_out: Option<TrackFade>) -> Plan {
    let mut clips: Vec<Clip> = Vec::new();
    let mut found: BTreeMap<ClipId, usize> = BTreeMap::new();
    let mut index = |clip: Clip| match found.get(clip.id()) {
        Some(&index) => {
            if let Some(sound) = clip.sound() {
                clips[index] = clips[index].clone().lengthened(sound_length(sound));
            }
            index
        }
        None => {
            found.insert(clip.id().clone(), clips.len());
            clips.push(clip);
            clips.len() - 1
        }
    };
    let mut placements = Vec::new();
    for Placed {
        clip,
        then,
        placement,
        ..
    } in placed
    {
        let clip = index(clip);
        let goes_on = then.zip(placement.goes_on).map(|(then, on)| GoesOn {
            clip: index(then),
            ..on
        });
        placements.push(Placement {
            clip,
            goes_on,
            ..placement
        });
    }
    for p in &mut placements {
        let read = p.goes_on.map_or(p.clip, |on| on.clip);
        p.count = p.count.min(clips[read].samples());
        p.fade_out = p.fade_out.min(p.count);
    }
    Plan::new(rate, clips, placements, held, fade_out)
}

/// `sound`, a voice's note, longer by `closing`, over which it fades itself
/// out, its approach still sized for the time it is held; any other as it
/// is.
fn closing_itself(sound: Sound, closing: Micros) -> Sound {
    match sound {
        Sound::Note(mut note) if closing.0 > 0 => {
            if let Instrument::Voice(voice) = &mut note.instrument {
                voice.approach_for.get_or_insert(note.length);
                note.length = Micros(note.length.0 + closing.0);
            }
            Sound::Note(note)
        }
        sound => sound,
    }
}

fn sound_length(sound: &Sound) -> Micros {
    match sound {
        Sound::Note(note) | Sound::Release(note) => note.length,
        Sound::Chord(chord) => chord.length,
        Sound::Hit(hit) => Hit::length_of(&hit.instrument).unwrap_or(Micros(0)),
    }
}

/// `sound` rendered for `length`; a chord at least until its last note
/// starts.
fn with_length(sound: Sound, length: Micros) -> Sound {
    match sound {
        Sound::Note(note) => Sound::Note(Note { length, ..note }),
        Sound::Chord(chord) => {
            let offsets = match &chord.spread {
                Spread::Offsets(offsets) => offsets.clone(),
                Spread::Natural => Chord::natural_offsets(
                    &chord.instrument,
                    &chord.hz,
                    chord.direction,
                    &chord.emphasis,
                    chord.seed,
                )
                .unwrap_or_default(),
            };
            let last = offsets.iter().max().map_or(0, |offset| offset.0 + 1);
            Sound::Chord(Chord {
                length: Micros(length.0.max(last)),
                ..chord
            })
        }
        _ => unreachable!("a clip is a note or a chord"),
    }
}

/// A chord of `instrument` at `hz` as level 1 plays it, held
/// `chord.length`, the organ's on its written keys.
fn stroke(instrument: &Instrument, chord: &TrackChord, hz: Vec<f64>, seed: u64) -> Sound {
    let mut sound = Chord::new(instrument.clone(), hz, chord.length)
        .direction(chord.direction)
        .spread(chord.spread.clone())
        .emphasis(chord.emphasis.clone())
        .palm_mute(chord.palm_mute)
        .swell(chord.swell)
        .seed(seed);
    if let Some(accent) = &chord.accent {
        sound = sound.accent(accent.clone());
    }
    if instrument.kind() == InstrumentKind::Organ {
        sound.keys = chord.pitches.iter().map(|&pitch| key_of(pitch)).collect();
    }
    Sound::Chord(sound)
}

/// A chord on an instrument without level-1 chords, as notes struck at
/// once (or at the offsets of [`Spread::Offsets`]), each held to the chord's
/// end; the accent's boost on every note equal in pitch to the accented
/// one. Checked as a level-1 chord is: its pitches, its length, its
/// accent, its emphases, its spread.
fn block(
    checker: &Renderer,
    instrument: &Instrument,
    chord: &TrackChord,
    hz: &[f64],
    seed: u64,
    at: usize,
) -> Result<Vec<(Micros, f64, Sound)>, Error> {
    let note = |hz: f64, pitch: Pitch, length: Micros, emphasis: f64| {
        Sound::Note(keyed(
            Note::new(instrument.clone(), hz, length)
                .seed(seed)
                .emphasis(emphasis),
            pitch,
        ))
    };
    for (&hz, &pitch) in hz.iter().zip(&chord.pitches) {
        checker
            .check_event(&note(hz, pitch, Micros(1), 0.0))
            .map_err(|e| at_event(e, at))?;
    }
    check_length(chord.length, MAX_NOTE).map_err(|e| at_event(e, at))?;
    let boosted = match &chord.accent {
        Some(accent) if accent.index >= hz.len() => {
            return Err(Error::AccentOutOfRange {
                index: accent.index,
                notes: hz.len(),
            });
        }
        Some(accent) if !accent.boost_db.is_finite() || accent.boost_db > MAX_BOOST_DB => {
            return Err(Error::InvalidBoost {
                boost_db: accent.boost_db,
            });
        }
        Some(accent) => Some((hz[accent.index], from_db(accent.boost_db))),
        None => None,
    };
    check_emphases(instrument, &chord.emphasis, hz.len()).map_err(|e| at_event(e, at))?;
    check_palm(instrument, chord.palm_mute)?;
    check_swell(instrument, chord.swell)?;
    let offsets = match &chord.spread {
        Spread::Natural => vec![Micros(0); hz.len()],
        Spread::Offsets(offsets) => {
            let wrong = Error::InvalidSpread { at: Some(at) };
            if offsets.len() != hz.len()
                || offsets.iter().any(|&o| o.0 < 0 || o >= chord.length)
                || !offsets.contains(&Micros(0))
            {
                return Err(wrong);
            }
            offsets.clone()
        }
    };
    Ok(hz
        .iter()
        .zip(&chord.pitches)
        .zip(offsets)
        .enumerate()
        .map(|(i, ((&hz, &pitch), offset))| {
            let share = match boosted {
                Some((exact, boost)) if exact == hz => boost,
                _ => 1.0,
            };
            let length = Micros(chord.length.0 - offset.0);
            let emphasis = chord.emphasis.get(i).copied().unwrap_or(0.0);
            (offset, share, note(hz, pitch, length, emphasis))
        })
        .collect())
}

/// `phone` of a note on `instrument`, none where it is the voice's own.
fn own_phone(instrument: &Instrument, phone: Option<Phone>) -> Option<Phone> {
    match instrument {
        Instrument::Voice(voice) => phone.filter(|phone| *phone != voice.phone),
        _ => phone,
    }
}

/// `instrument` as it plays the note at `at` on `phone`: a voice singing
/// it; in a melody (`lined`) it cannot change between humming and singing.
fn with_phone(
    instrument: &Instrument,
    phone: Option<Phone>,
    lined: bool,
    at: usize,
) -> Result<Instrument, Error> {
    let Some(phone) = phone else {
        return Ok(instrument.clone());
    };
    let Instrument::Voice(sung) = instrument else {
        return Err(unsupported(instrument, Capability::Phone));
    };
    if lined && (phone == Phone::Hum || sung.phone == Phone::Hum) {
        return Err(unsupported(instrument, Capability::Phone));
    }
    if !voice::sings(sung, phone) {
        return Err(Error::InvalidVowel { at: Some(at) });
    }
    Ok(Instrument::Voice(sung.clone().phone(phone)))
}

/// The written key of `pitch`: its key, whatever its cents.
pub(crate) fn key_of(pitch: Pitch) -> u8 {
    match pitch {
        Pitch::Key(key) | Pitch::Exact { key, .. } => key,
    }
}

/// `note` played on the written key of `pitch` on the organ, which
/// reads it ([`Note::key`]); on another instrument as it is.
fn keyed(note: Note, pitch: Pitch) -> Note {
    match note.instrument {
        Instrument::Organ(_) => note.key(key_of(pitch)),
        _ => note,
    }
}

/// The onset a note alone starts with by `join`: its own for
/// [`Join::Auto`], and for [`Onset::Natural`] on the organ, the voice and the
/// guitar; the join's onset on an instrument of tongued onsets (the flute,
/// the clarinet); a slur, which needs a note before it, on none.
fn onset(instrument: &Instrument, join: Join) -> Result<Onset, Error> {
    let what = match join {
        Join::Auto => return Ok(Onset::Natural),
        Join::Onset(onset) if instrument.supports(Capability::Tongued) => return Ok(onset),
        Join::Onset(Onset::Natural) if starts_anew(instrument.kind()) => {
            return Ok(Onset::Natural);
        }
        Join::Slur => Capability::Slur,
        Join::Onset(_) => Capability::Tongued,
    };
    Err(unsupported(instrument, what))
}

/// Whether a note of `kind`, no wind and no bowed cello, may be told to start anew, as a
/// note of the voice does and each of the organ, the guitar and the plucked cello does
/// by itself.
fn starts_anew(kind: InstrumentKind) -> bool {
    matches!(
        kind,
        InstrumentKind::Organ
            | InstrumentKind::Voice
            | InstrumentKind::Guitar
            | InstrumentKind::PluckedCello
    )
}

pub(crate) fn check_gain(gain_db: f64, at: Option<usize>) -> Result<(), Error> {
    if !gain_db.is_finite() || gain_db > MAX_BOOST_DB {
        return Err(Error::InvalidGain { gain_db, at });
    }
    Ok(())
}

/// `error` of level 1 with its `at` naming the event at `at`.
fn at_event(error: Error, at: usize) -> Error {
    let at = Some(at);
    match error {
        Error::InvalidPitch { hz, .. } => Error::InvalidPitch { hz, at },
        Error::InvalidLength { length, .. } => Error::InvalidLength { length, at },
        Error::InvalidOnset {
            attack_fraction, ..
        } => Error::InvalidOnset {
            attack_fraction,
            at,
        },
        Error::InvalidSpread { .. } => Error::InvalidSpread { at },
        Error::InvalidEmphasis { .. } => Error::InvalidEmphasis { at },
        error => error,
    }
}

fn unsupported(instrument: &Instrument, what: Capability) -> Error {
    Error::Unsupported {
        instrument: instrument.kind(),
        what,
    }
}

/// The seed that draws how a harpist rolls the chord of `pitches` that starts at
/// `start` of `track`, its notes placed one by one: as that of a chord played as
/// one sound; 0, all as written, on other instruments.
pub(crate) fn roll_seed(track: &Track, start: Micros, pitches: &[Pitch]) -> u64 {
    match track.variation {
        _ if track.instrument.kind() != InstrumentKind::Harp => 0,
        Variation::Same => track.seed,
        Variation::PerSound => sound_seed(track.seed, start, pitches),
    }
}

/// The powers the planner gives the notes of a chord of `count`, from the lowest
/// up, written at one level: where one leads, taken to be the highest, the
/// others less.
pub(crate) fn chord_powers(leads: bool, count: usize) -> Vec<f64> {
    let under = if leads {
        harmony::level_under_lead(count).powi(2)
    } else {
        1.0
    };
    let mut powers = vec![under; count];
    if let Some(highest) = powers.last_mut() {
        *highest = 1.0;
    }
    powers
}

/// The seed of a sound of [`Variation::PerSound`]: the track's seed, the
/// sound's start and its pitches, mixed by SplitMix64.
pub(crate) fn sound_seed(seed: u64, start: Micros, pitches: &[Pitch]) -> u64 {
    let mut seed = hash(seed ^ start.0 as u64);
    for pitch in pitches {
        let (key, cents) = match *pitch {
            Pitch::Key(key) => (u64::from(key), 0),
            Pitch::Exact { key, cents } => (u64::from(key) | 1 << 8, cents.to_bits()),
        };
        seed = hash(hash(seed ^ key) ^ cents);
    }
    seed
}
