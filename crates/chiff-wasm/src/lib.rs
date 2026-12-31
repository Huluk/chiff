//! JavaScript interface to chiff: the Rust API as classes, by wasm-bindgen.
//! What describes music is JSON as in the C interface
//! (doc/dev/json.md), given as an object or as text. js/README.md
//! describes the package built from this crate.
//!
//! Times are µs and positions samples, both as JavaScript's numbers. What
//! chiff refuses throws an `Error` named `ChiffError` (`refused`). A panic
//! stops the module, as WebAssembly here cannot unwind: its message goes to
//! the console, and the module has to be made anew.

use chiff::{Data, Micros, Part, Stereo, improvise};
use chiff_json::failure::{CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_START, CODES};
use chiff_json::{Failure, Place};
use js_sys::{Float32Array, JSON, Object, Reflect};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** What chiff's JSON describes, as an object or as its text. */
export type Json = object | string;

/** Thrown for what chiff refuses. */
export interface ChiffError extends Error {
  name: "ChiffError";
  /** The kind, as the codes of chiff.h in lower case: "invalid_pitch". */
  code: string;
  /** The track of an error in a track, its index in the piece, if known. */
  track?: number;
  /** The event of an error in a track, its index in its track, if known. */
  event?: number;
}

/**
 * A sound: its samples, the one where it is let go, and the one where the time
 * of a run or a track starts (0 for any other sound).
 */
export interface Rendered {
  samples: Float32Array;
  held: number;
  leadIn: number;
}

/** A MIDI file, its times in µs. */
export interface Midi {
  /** Where each bar starts, and at last where the last one ends. */
  bars: number[];
  metres: [number, { beats: number; unit: number }][];
  parts: MidiPart[];
}

/** One instrument's notes in a MIDI file. */
export interface MidiPart {
  /** Of its track in the file. */
  name: string | null;
  file_track: number;
  channel: number;
  /** General MIDI's instrument, from 0. */
  program: number;
  /** General MIDI's key of a percussion instrument, on its channel. */
  percussion: number | null;
  /** To add to a timeline; null for an instrument chiff has not. */
  track: { instrument: object; style: Json; events: object[] } | null;
}

/** In LUFS over the loudest 400 ms, and dB. */
export interface Measured {
  loudest: number;
  peak: number;
}
"#;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn log_error(message: &str);
}

#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| log_error(&format!("chiff: {info}"))));
}

/// The organ's stops where this build holds them, unless `organ` is false.
fn data(organ: Option<bool>) -> Data {
    #[cfg(feature = "organ")]
    if organ != Some(false) {
        return chiff_organ::data();
    }
    #[cfg(not(feature = "organ"))]
    let _ = organ;
    Data::default()
}

/// `failure` as the error to throw.
fn refused(failure: Failure) -> JsValue {
    let Failure {
        code,
        message,
        place: Place { track, event },
    } = failure;
    let name = CODES
        .iter()
        .find(|(_, number)| *number == code)
        .map_or("CHIFF_ERROR_OTHER", |(name, _)| name);
    let error = js_sys::Error::new(&message);
    error.set_name("ChiffError");
    let name = name.trim_start_matches("CHIFF_ERROR_").to_lowercase();
    set(&error, "code", &name.into());
    for (key, index) in [("track", track), ("event", event)] {
        if let Some(index) = index {
            set(&error, key, &(index as f64).into());
        }
    }
    error.into()
}

fn chiff_refused(error: chiff::Error) -> JsValue {
    refused(Failure::from(&error))
}

fn set(object: &JsValue, key: &str, value: &JsValue) {
    // Fails for frozen objects and setters that throw: not for ours.
    let _ = Reflect::set(object, &key.into(), value);
}

/// The text of `json`, an object or text already.
fn text(json: &JsValue) -> Result<String, JsValue> {
    if let Some(text) = json.as_string() {
        return Ok(text);
    }
    // Undefined for what JSON has no form of, whatever js-sys says.
    JsValue::from(JSON::stringify(json)?)
        .as_string()
        .ok_or_else(|| refused(Failure::new(CHIFF_ERROR_BAD_JSON, "not JSON")))
}

fn micros(time: Option<f64>) -> Result<Micros, JsValue> {
    let time = time.unwrap_or(0.0);
    if !time.is_finite() {
        let says = format!("time {time} is not finite");
        return Err(refused(Failure::new(CHIFF_ERROR_INVALID_START, says)));
    }
    Ok(Micros(time.round() as i64))
}

/// Whether this build holds the organ's stops (CC BY-SA 4.0).
#[wasm_bindgen(js_name = hasOrgan)]
pub fn has_organ() -> bool {
    cfg!(feature = "organ")
}

/// Renders the sound `request` describes at `sampleRate`; without the organ's
/// stops, as in a build that holds none, if `organ` is false.
#[wasm_bindgen(unchecked_return_type = "Rendered")]
pub fn render(
    #[wasm_bindgen(unchecked_param_type = "Json")] request: &JsValue,
    #[wasm_bindgen(js_name = sampleRate)] sample_rate: u32,
    organ: Option<bool>,
) -> Result<Object, JsValue> {
    let sound = chiff_json::sound(&text(request)?)
        .and_then(|request| request.render(sample_rate, data(organ)))
        .map_err(refused)?;
    Ok(rendered(&sound))
}

fn rendered(sound: &chiff::Samples) -> Object {
    let rendered = Object::new();
    let samples = Float32Array::from(sound.samples.as_slice());
    set(&rendered, "samples", &samples);
    set(&rendered, "held", &(sound.held as f64).into());
    set(&rendered, "leadIn", &(sound.lead_in as f64).into());
    rendered
}

/// The notes of a left hand written under the melody of `track`, as events
/// to add to one.
#[wasm_bindgen(js_name = arrangeLeftHand, unchecked_return_type = "object[]")]
pub fn arrange_left_hand(
    #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
    #[wasm_bindgen(js_name = leftHand, unchecked_param_type = "Json")] left_hand: &JsValue,
) -> Result<JsValue, JsValue> {
    let notes = chiff_json::left_hand_json(&text(track)?, &text(left_hand)?).map_err(refused)?;
    JSON::parse(&notes)
}

/// The ornaments `track` is played with, those its `ornaments` improvise or
/// give, each as `[event, ornament]`, the shape of its `given` ones.
#[wasm_bindgen(js_name = findOrnaments, unchecked_return_type = "[number, string | object][]")]
pub fn find_ornaments(
    #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
) -> Result<JsValue, JsValue> {
    JSON::parse(&chiff_json::ornaments_json(&text(track)?).map_err(refused)?)
}

/// Notes under the melody of `track` for the hand that plays it, as events to
/// add to it.
#[wasm_bindgen(js_name = arrangeRightHand, unchecked_return_type = "object[]")]
pub fn arrange_right_hand(
    #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
    #[wasm_bindgen(js_name = rightHand, unchecked_param_type = "Json")] right_hand: &JsValue,
) -> Result<JsValue, JsValue> {
    let notes = chiff_json::right_hand_json(&text(track)?, &text(right_hand)?).map_err(refused)?;
    JSON::parse(&notes)
}

/// The notes with which a guitar accompanies the tune of `track`, fingerstyle, as
/// events to add to it.
#[wasm_bindgen(js_name = arrangeFingerstyle, unchecked_return_type = "object[]")]
pub fn arrange_fingerstyle(
    #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "Json")] fingerstyle: &JsValue,
) -> Result<JsValue, JsValue> {
    let notes =
        chiff_json::fingerstyle_json(&text(track)?, &text(fingerstyle)?).map_err(refused)?;
    JSON::parse(&notes)
}

/// Chords to accompany `tune` in its key, each with its tick.
#[wasm_bindgen(js_name = findChords, unchecked_return_type = "[number, object][]")]
pub fn find_chords(
    #[wasm_bindgen(unchecked_param_type = "Json")] tune: &JsValue,
) -> Result<JsValue, JsValue> {
    JSON::parse(&chiff_json::chords_json(&text(tune)?).map_err(refused)?)
}

/// The key of `tune`, guessed, as its `key` takes it; null without notes.
#[wasm_bindgen(js_name = findKey, unchecked_return_type = "{ tonic: number; mode: string } | null")]
pub fn find_key(
    #[wasm_bindgen(unchecked_param_type = "Json")] tune: &JsValue,
) -> Result<JsValue, JsValue> {
    JSON::parse(&chiff_json::key_json(&text(tune)?).map_err(refused)?)
}

/// The MIDI keys to play each of `chords` on, near the chord before.
#[wasm_bindgen(js_name = findVoicings, unchecked_return_type = "number[][]")]
pub fn find_voicings(
    #[wasm_bindgen(unchecked_param_type = "Json")] chords: &JsValue,
) -> Result<JsValue, JsValue> {
    JSON::parse(&chiff_json::voicings_json(&text(chords)?).map_err(refused)?)
}

/// The strums of a guitar for `tune`, by the chords of `strumming`, in ticks.
#[wasm_bindgen(js_name = arrangeStrums, unchecked_return_type = "object[]")]
pub fn arrange_strums(
    #[wasm_bindgen(unchecked_param_type = "Json")] tune: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "Json")] strumming: &JsValue,
) -> Result<JsValue, JsValue> {
    let strums = chiff_json::strums_json(&text(tune)?, &text(strumming)?).map_err(refused)?;
    JSON::parse(&strums)
}

/// The keys a guitar plays a chord with, rising: `grip` holds the `chord` and,
/// if it is not equal temperament, the `tuning`.
#[wasm_bindgen(js_name = findGrip, unchecked_return_type = "number[]")]
pub fn find_grip(
    #[wasm_bindgen(unchecked_param_type = "Json")] grip: &JsValue,
) -> Result<JsValue, JsValue> {
    JSON::parse(&chiff_json::grip_json(&text(grip)?).map_err(refused)?)
}

/// The tick of the first bar line of `tune`.
#[wasm_bindgen(js_name = findDownbeat)]
pub fn find_downbeat(
    #[wasm_bindgen(unchecked_param_type = "Json")] tune: &JsValue,
) -> Result<f64, JsValue> {
    let downbeat = chiff_json::downbeat(&text(tune)?).map_err(refused)?;
    Ok(downbeat as f64)
}

/// Reads a MIDI file: its bars and its parts, each with the track to play,
/// by the instruments `choices` names or those of the file.
#[wasm_bindgen(js_name = readMidi, unchecked_return_type = "Midi")]
pub fn read_midi(
    bytes: &[u8],
    #[wasm_bindgen(unchecked_param_type = "Json | null")] choices: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let choices = choices.map(|json| text(&json)).transpose()?;
    JSON::parse(&chiff_json::midi_json(bytes, choices.as_deref()).map_err(refused)?)
}

/// What the tracks of a piece share: sample rate, A4, tuning.
#[wasm_bindgen]
pub struct Session(chiff::Session);

#[wasm_bindgen]
impl Session {
    /// Without the organ's stops, as in a build that holds none, if `organ`
    /// is false.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Json")] session: &JsValue,
        organ: Option<bool>,
    ) -> Result<Session, JsValue> {
        let session = chiff_json::session(&text(session)?, data(organ)).map_err(refused)?;
        Ok(Session(session))
    }

    /// Renders `track` alone, all of it at once: what a timeline with nothing
    /// but it gives.
    #[wasm_bindgen(unchecked_return_type = "Rendered")]
    pub fn render(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
    ) -> Result<Object, JsValue> {
        let track = chiff_json::track(&text(track)?).map_err(refused)?;
        let sound = self.0.render(&track);
        let sound = sound.map_err(|e| refused(Failure::planning(&e)))?;
        Ok(rendered(&sound))
    }
}

/// The timing a player adds, from the track with the melody; for every track
/// that shares its beat.
#[wasm_bindgen]
pub struct Rubato(improvise::Rubato);

#[wasm_bindgen]
impl Rubato {
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "Json")] style: &JsValue,
    ) -> Result<Rubato, JsValue> {
        let style = chiff_json::rubato_style(&text(style)?).map_err(refused)?;
        let track = chiff_json::track(&text(track)?).map_err(refused)?;
        Ok(Rubato(improvise::rubato(&track, style)))
    }

    /// When what is written at `time` µs is played.
    pub fn at(&self, time: f64) -> Result<f64, JsValue> {
        Ok(self.0.at(micros(Some(time))?).0 as f64)
    }
}

/// Finished mono audio, shared by all it sounds in.
#[wasm_bindgen]
pub struct Audio(Part);

#[wasm_bindgen]
impl Audio {
    #[wasm_bindgen(constructor)]
    pub fn new(
        samples: Vec<f32>,
        #[wasm_bindgen(js_name = sampleRate)] sample_rate: u32,
    ) -> Result<Audio, JsValue> {
        let part = Part::audio(samples, sample_rate).map_err(chiff_refused)?;
        Ok(Audio(part))
    }
}

/// A piece: tracks and finished audio, rendered as asked and read by mixers.
#[wasm_bindgen]
pub struct Timeline(chiff::Timeline);

#[wasm_bindgen]
impl Timeline {
    /// An empty one, its peaks held at -1 dBFS unless `unlimited`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(js_name = sampleRate)] sample_rate: u32,
        unlimited: Option<bool>,
    ) -> Result<Timeline, JsValue> {
        let timeline = chiff::Timeline::new(sample_rate).map_err(chiff_refused)?;
        Ok(Timeline(if unlimited == Some(true) {
            timeline.unlimited()
        } else {
            timeline
        }))
    }

    /// Puts it in stereo: a part panned wholly to one side is quieter by
    /// `levelDb` (8 unless given) and later by `delay` µs (400) on the other.
    /// Mixers made from then on give a left and a right sample in turns.
    pub fn stereo(
        &mut self,
        #[wasm_bindgen(js_name = levelDb)] level_db: Option<f64>,
        delay: Option<f64>,
    ) -> Result<(), JsValue> {
        let mut stereo = Stereo::default();
        if let Some(level_db) = level_db {
            stereo = stereo.level_db(level_db);
        }
        if delay.is_some() {
            stereo = stereo.delay(micros(delay)?);
        }
        self.0 = self.0.clone().stereo(stereo).map_err(chiff_refused)?;
        Ok(())
    }

    /// Puts it in a room, `small`, `hall` or `church`, or in none if not
    /// given; `amount` (0 to 1, 1 unless given) is how much of it is heard. For mixers made from then on.
    pub fn room(
        &mut self,
        #[wasm_bindgen(unchecked_optional_param_type = "\"small\" | \"hall\" | \"church\" | null")]
        kind: Option<String>,
        #[wasm_bindgen(unchecked_optional_param_type = "number | null")] amount: Option<f64>,
    ) -> Result<(), JsValue> {
        let room = kind.map(|kind| chiff_json::room(&kind, amount.unwrap_or(1.0)));
        let room = room.transpose().map_err(refused)?;
        self.0 = self.0.clone().room(room).map_err(chiff_refused)?;
        Ok(())
    }

    /// An empty one that takes the sounds it has in common with `other` from
    /// there.
    pub fn sharing(other: &Timeline) -> Timeline {
        Timeline(chiff::Timeline::sharing(&other.0))
    }

    /// Adds a track, its 0 at `at` µs, louder by `gainDb`, at `pan`, in stereo
    /// from -1, left, to 1, right.
    #[wasm_bindgen(js_name = addTrack)]
    pub fn add_track(
        &mut self,
        session: &Session,
        #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
        at: Option<f64>,
        #[wasm_bindgen(js_name = gainDb)] gain_db: Option<f64>,
        pan: Option<f64>,
    ) -> Result<(), JsValue> {
        let track = chiff_json::track(&text(track)?).map_err(refused)?;
        self.add_planned(session, &track, at, gain_db, pan)
    }

    /// As `addTrack`, the track played in `rubato`.
    #[wasm_bindgen(js_name = addTrackInRubato)]
    pub fn add_track_in_rubato(
        &mut self,
        session: &Session,
        #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
        rubato: &Rubato,
        at: Option<f64>,
        #[wasm_bindgen(js_name = gainDb)] gain_db: Option<f64>,
        pan: Option<f64>,
    ) -> Result<(), JsValue> {
        let track = chiff_json::track(&text(track)?).map_err(refused)?;
        self.add_planned(session, &rubato.0.apply(track), at, gain_db, pan)
    }

    fn add_planned(
        &mut self,
        session: &Session,
        track: &chiff::Track,
        at: Option<f64>,
        gain_db: Option<f64>,
        pan: Option<f64>,
    ) -> Result<(), JsValue> {
        let part = Part::track(&session.0, track).map_err(|e| refused(Failure::planning(&e)))?;
        self.add(part, at, gain_db, pan)
    }

    /// Adds `audio` from `at` µs on, louder by `gainDb`, at `pan`.
    #[wasm_bindgen(js_name = addAudio)]
    pub fn add_audio(
        &mut self,
        audio: &Audio,
        at: Option<f64>,
        #[wasm_bindgen(js_name = gainDb)] gain_db: Option<f64>,
        pan: Option<f64>,
    ) -> Result<(), JsValue> {
        self.add(audio.0.clone(), at, gain_db, pan)
    }

    fn add(
        &mut self,
        part: Part,
        at: Option<f64>,
        gain_db: Option<f64>,
        pan: Option<f64>,
    ) -> Result<(), JsValue> {
        let part = part.at(micros(at)?).gain_db(gain_db.unwrap_or(0.0));
        let part = part.pan(pan.unwrap_or(0.0));
        self.0.add(part).map_err(chiff_refused)
    }

    /// Renders the sound needed soonest from sample `from` on; false once
    /// none is left.
    #[wasm_bindgen(js_name = renderNext)]
    pub fn render_next(&self, from: f64) -> Result<bool, JsValue> {
        self.0.render_next(from as u64).map_err(chiff_refused)
    }

    /// The sample up to which a mixer going to `from` can be read now.
    pub fn ready(&self, from: f64) -> f64 {
        self.0.ready(from as u64) as f64
    }

    /// Samples from the first to the end of what ends last.
    #[wasm_bindgen(getter)]
    pub fn samples(&self) -> f64 {
        self.0.samples() as f64
    }

    /// Samples from the first to where the last note is let go, or audio ends if
    /// that is later: 0:00 of a repeat of the piece falls there.
    #[wasm_bindgen(getter)]
    pub fn held(&self) -> f64 {
        self.0.held() as f64
    }

    /// The sample that 0:00 falls on: a mixer starts this much sooner, so that
    /// the first notes are heard on time.
    #[wasm_bindgen(getter, js_name = leadIn)]
    pub fn lead_in(&self) -> f64 {
        self.0.lead_in() as f64
    }

    /// The sample that `at` µs falls on, the lead-in counted.
    #[wasm_bindgen(js_name = sampleAt)]
    pub fn sample_at(&self, at: f64) -> Result<f64, JsValue> {
        Ok(self.0.sample_at(micros(Some(at))?) as f64)
    }

    /// About how loud the loudest 400 ms are, in LUFS, rendered or not;
    /// `-Infinity` for silence.
    pub fn estimate(&self) -> f64 {
        self.0.estimate()
    }

    /// How loud it is; undefined before all is rendered.
    #[wasm_bindgen(unchecked_return_type = "Measured | undefined")]
    pub fn measure(&self) -> JsValue {
        let Some(measured) = self.0.measure() else {
            return JsValue::UNDEFINED;
        };
        let object = Object::new();
        set(&object, "loudest", &measured.loudest.into());
        set(&object, "peak", &measured.peak.into());
        object.into()
    }

    /// The largest absolute sample from 0 to the end, or to the first sound
    /// not rendered yet; 0 without samples.
    pub fn peak(&self) -> f32 {
        self.0.peak()
    }

    /// A play head at the start, of what the timeline holds now.
    pub fn mixer(&self) -> Mixer {
        Mixer(self.0.mixer())
    }
}

/// A play head on a timeline.
#[wasm_bindgen]
pub struct Mixer(chiff::Mixer);

#[wasm_bindgen]
impl Mixer {
    /// Fills `out` with the next samples and gives how many were the
    /// piece's and rendered, the rest silence. In stereo a left and a right
    /// sample take turns, and both count.
    pub fn fill(&mut self, out: &mut [f32]) -> usize {
        self.0.fill(out)
    }

    /// Goes to a sample.
    pub fn seek(&mut self, sample: f64) {
        self.0.seek(sample as u64);
    }

    /// The sample the next fill starts with.
    #[wasm_bindgen(getter)]
    pub fn position(&self) -> f64 {
        self.0.position() as f64
    }

    /// The timeline's samples when the mixer was made.
    #[wasm_bindgen(getter)]
    pub fn samples(&self) -> f64 {
        self.0.samples() as f64
    }

    /// 1, or 2 in stereo.
    #[wasm_bindgen(getter)]
    pub fn channels(&self) -> usize {
        self.0.channels()
    }

    #[wasm_bindgen(getter, js_name = sampleRate)]
    pub fn sample_rate(&self) -> u32 {
        self.0.sample_rate()
    }
}
