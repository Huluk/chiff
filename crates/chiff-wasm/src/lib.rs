//! JavaScript interface to chiff: the Rust API as classes, by wasm-bindgen.
//! What describes music is JSON as in the C interface
//! (doc/c-interface.md), given as an object or as text. js/README.md
//! describes the package built from this crate.
//!
//! Times are µs and positions samples, both as JavaScript's numbers. What
//! chiff refuses throws an `Error` named `ChiffError` (`refused`). A panic
//! stops the module, as WebAssembly here cannot unwind: its message goes to
//! the console, and the module has to be made anew.

use chiff::{Data, Micros, Part, improvise};
use chiff_json::failure::{
    CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_INDEX, CHIFF_ERROR_INVALID_START, CODES,
};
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
  /** The track of a planning error, its index in the piece, if known. */
  track?: number;
  /** The event of a planning error, its index in its track, if known. */
  event?: number;
}

/** A sound: its samples, and the one where it is let go. */
export interface Rendered {
  samples: Float32Array;
  held: number;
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

fn data() -> Data {
    #[cfg(feature = "organ")]
    return chiff_organ::data();
    #[cfg(not(feature = "organ"))]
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

/// Renders the sound `request` describes at `sampleRate`.
#[wasm_bindgen(unchecked_return_type = "Rendered")]
pub fn render(
    #[wasm_bindgen(unchecked_param_type = "Json")] request: &JsValue,
    #[wasm_bindgen(js_name = sampleRate)] sample_rate: u32,
) -> Result<Object, JsValue> {
    let sound = chiff_json::sound(&text(request)?)
        .and_then(|request| request.render(sample_rate, data()))
        .map_err(refused)?;
    let rendered = Object::new();
    let samples = Float32Array::from(sound.samples.as_slice());
    set(&rendered, "samples", &samples);
    set(&rendered, "held", &(sound.held as f64).into());
    Ok(rendered)
}

/// The notes of a left hand written under the melody of `track`, as events
/// to add to one.
#[wasm_bindgen(js_name = scoreLeftHand, unchecked_return_type = "object[]")]
pub fn score_left_hand(
    #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
    #[wasm_bindgen(js_name = leftHand, unchecked_param_type = "Json")] left_hand: &JsValue,
) -> Result<JsValue, JsValue> {
    let notes = chiff_json::left_hand_json(&text(track)?, &text(left_hand)?).map_err(refused)?;
    JSON::parse(&notes)
}

/// What tracks are planned under: sample rate, A4, tuning.
#[wasm_bindgen]
pub struct Session(chiff::Session);

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Json")] session: &JsValue,
    ) -> Result<Session, JsValue> {
        let session = chiff_json::session(&text(session)?, data()).map_err(refused)?;
        Ok(Session(session))
    }

    /// Plans the tracks of one piece, an array of them.
    pub fn plan(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Json")] tracks: &JsValue,
    ) -> Result<Plans, JsValue> {
        let plans = chiff_json::tracks(&text(tracks)?)
            .and_then(|tracks| chiff_json::plan(&self.0, &tracks))
            .map_err(refused)?;
        Ok(Plans(plans))
    }
}

/// The plans of a piece, one per track.
#[wasm_bindgen]
pub struct Plans(Vec<chiff::Plan>);

impl Plans {
    fn track(&self, track: usize) -> Result<&chiff::Plan, JsValue> {
        let missing = || no_index("track", track, self.0.len());
        self.0.get(track).ok_or_else(missing)
    }
}

fn no_index(what: &str, index: usize, count: usize) -> JsValue {
    let says = format!("{what} {index} of {count}");
    refused(Failure::new(CHIFF_ERROR_INVALID_INDEX, says))
}

#[wasm_bindgen]
impl Plans {
    /// Each track's clips and where they sound, as `chiff_plans_json` gives
    /// them.
    #[wasm_bindgen(js_name = toJSON, unchecked_return_type = "object[]")]
    pub fn to_json(&self) -> Result<JsValue, JsValue> {
        JSON::parse(&chiff_json::plans_json(&self.0).map_err(refused)?)
    }

    /// About how loud a track is, in LUFS over its loudest 400 ms;
    /// `-Infinity` for silence.
    pub fn loudness(&self, track: usize) -> Result<f64, JsValue> {
        Ok(self.track(track)?.loudness())
    }

    /// The samples of one clip of a track.
    #[wasm_bindgen(js_name = renderClip)]
    pub fn render_clip(&self, track: usize, clip: usize) -> Result<Float32Array, JsValue> {
        let plan = self.track(track)?;
        let missing = || no_index("clip", clip, plan.clips().len());
        let clip = plan.clips().get(clip).ok_or_else(missing)?;
        let samples = chiff::Renderer::new(plan.sample_rate())
            .and_then(|renderer| renderer.with_data(data()).render_clip(clip))
            .map_err(chiff_refused)?
            .samples;
        Ok(Float32Array::from(samples.as_slice()))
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

    /// An empty one that takes the sounds it has in common with `other` from
    /// there.
    pub fn sharing(other: &Timeline) -> Timeline {
        Timeline(chiff::Timeline::sharing(&other.0))
    }

    /// Adds a track, its 0 at `at` µs, louder by `gainDb`.
    #[wasm_bindgen(js_name = addTrack)]
    pub fn add_track(
        &mut self,
        session: &Session,
        #[wasm_bindgen(unchecked_param_type = "Json")] track: &JsValue,
        at: Option<f64>,
        #[wasm_bindgen(js_name = gainDb)] gain_db: Option<f64>,
    ) -> Result<(), JsValue> {
        let track = chiff_json::track(&text(track)?).map_err(refused)?;
        self.add_planned(session, &track, at, gain_db)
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
    ) -> Result<(), JsValue> {
        let track = chiff_json::track(&text(track)?).map_err(refused)?;
        self.add_planned(session, &rubato.0.apply(track), at, gain_db)
    }

    fn add_planned(
        &mut self,
        session: &Session,
        track: &chiff::Track,
        at: Option<f64>,
        gain_db: Option<f64>,
    ) -> Result<(), JsValue> {
        let part = Part::track(&session.0, track)
            .map_err(|e| refused(Failure::planning(&e).in_track(0)))?;
        self.add(part, at, gain_db)
    }

    /// Adds `audio` from `at` µs on, louder by `gainDb`.
    #[wasm_bindgen(js_name = addAudio)]
    pub fn add_audio(
        &mut self,
        audio: &Audio,
        at: Option<f64>,
        #[wasm_bindgen(js_name = gainDb)] gain_db: Option<f64>,
    ) -> Result<(), JsValue> {
        self.add(audio.0.clone(), at, gain_db)
    }

    fn add(&mut self, part: Part, at: Option<f64>, gain_db: Option<f64>) -> Result<(), JsValue> {
        let part = part.at(micros(at)?).gain_db(gain_db.unwrap_or(0.0));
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

    /// Samples from 0 to the end of what ends last.
    #[wasm_bindgen(getter)]
    pub fn samples(&self) -> f64 {
        self.0.samples() as f64
    }

    /// The sample that something at `at` µs starts on.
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
    /// piece's and rendered, the rest silence.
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
}
