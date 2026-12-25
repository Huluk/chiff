//! Level 2 through C: sessions, tracks planned into plans, clips rendered
//! from them; the plans written as JSON.

use std::ffi::{CStr, CString, c_char, c_int};
use std::ptr;

use chiff::{Clip, Data, Error, Plan, Renderer, Session, Skip, Track};
use serde::Serialize;

use crate::request::ReadError;
use crate::request::track::{SessionError, parse_track, parse_tracks};
use crate::{
    CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_BUFFER, CHIFF_ERROR_INVALID_DATA,
    CHIFF_ERROR_INVALID_INDEX, CHIFF_ERROR_INVALID_KEY, CHIFF_ERROR_INVALID_UTF8,
    CHIFF_ERROR_NULL_ARGUMENT, CHIFF_ERROR_OTHER, CHIFF_OK, ChiffData, Failure, code_of, data_of,
    fail, guarded,
};

/// What tracks are planned under: `chiff::Session`, and the data it was
/// given, which its plans keep.
pub struct ChiffSession {
    pub(crate) session: Session,
    data: Data,
}

/// The plans of one planning call, one per track, with the data their
/// clips render with and their JSON.
pub struct ChiffPlans {
    pub(crate) plans: Vec<Plan>,
    data: Data,
    json: CString,
}

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<ChiffSession>();
    send_sync::<ChiffPlans>();
};

/// Where a planning error lies: its track and its event (its index in
/// the track's `events`), `usize::MAX` where not known.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChiffErrorPlace {
    pub track: usize,
    pub event: usize,
}

pub(crate) const UNKNOWN: ChiffErrorPlace = ChiffErrorPlace {
    track: usize::MAX,
    event: usize::MAX,
};

/// The NUL-terminated UTF-8 string at `json`, or the failure of a null
/// pointer (named `name`) or of bytes not UTF-8.
///
/// # Safety
///
/// `json` is null or points to a NUL-terminated string that stays
/// unchanged while the result is used.
pub(crate) unsafe fn text<'a>(json: *const c_char, name: &str) -> Result<&'a str, Failure> {
    if json.is_null() {
        return Err(Failure(
            CHIFF_ERROR_NULL_ARGUMENT,
            format!("{name} is NULL"),
        ));
    }
    // SAFETY: not null, NUL-terminated by the caller's promise.
    unsafe { CStr::from_ptr(json) }
        .to_str()
        .map_err(|e| Failure(CHIFF_ERROR_INVALID_UTF8, e.to_string()))
}

/// Makes the session `json` describes, with `data`, into `out`.
///
/// # Safety
///
/// - `json` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `out` is null or points to a `ChiffSession *` writable during the
///   call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_session_new(
    json: *const c_char,
    data: *const ChiffData,
    out: *mut *mut ChiffSession,
) -> c_int {
    if out.is_null() {
        return fail(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into());
    }
    // SAFETY: out is not null and writable, by the contract above.
    unsafe { out.write(ptr::null_mut()) };
    let made = guarded(|| {
        // SAFETY: by the contract above.
        let json = unsafe { text(json, "json") }?;
        let data = data_of(data).ok_or_else(|| {
            Failure(
                CHIFF_ERROR_INVALID_DATA,
                "data is neither NULL nor chiff_organ_data()".into(),
            )
        })?;
        let session = crate::request::track::session(json, data.clone()).map_err(|e| match e {
            SessionError::Json(e) => Failure(CHIFF_ERROR_BAD_JSON, e.to_string()),
            SessionError::Chiff(e) => Failure(code_of(&e), e.to_string()),
        })?;
        Ok(ChiffSession { session, data })
    });
    match made {
        Ok(session) => {
            // SAFETY: as above.
            unsafe { out.write(Box::into_raw(Box::new(session))) };
            CHIFF_OK
        }
        Err(code) => code,
    }
}

/// Frees a session `chiff_session_new` made; nothing for null. Its plans
/// stay.
///
/// # Safety
///
/// `session` is null or what `chiff_session_new` put into its `out`,
/// not freed since, and no call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_session_free(session: *mut ChiffSession) {
    if !session.is_null() {
        // SAFETY: a box chiff_session_new released, by the contract above.
        drop(unsafe { Box::from_raw(session) });
    }
}

/// Plans the track `json` describes under `session` into `out`, as a
/// piece of that one track (its place's track 0).
///
/// # Safety
///
/// - `session` is null or a live session of `chiff_session_new`.
/// - `json` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `out` is null or points to a `ChiffPlans *` writable during the
///   call; `place` is null or points to a writable `ChiffErrorPlace`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_plan(
    session: *const ChiffSession,
    json: *const c_char,
    out: *mut *mut ChiffPlans,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        plan_with(session, json, out, place, |json| {
            parse_track(json)
                .map(|track| vec![track])
                .map_err(|e| (Some(0), e))
        })
    }
}

/// Plans the tracks of one piece, the JSON array `json`, under
/// `session` into `out`, one plan per track in their order.
///
/// # Safety
///
/// As `chiff_plan`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_plan_all(
    session: *const ChiffSession,
    json: *const c_char,
    out: *mut *mut ChiffPlans,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe { plan_with(session, json, out, place, parse_tracks) }
}

/// # Safety
///
/// As `chiff_plan`.
unsafe fn plan_with(
    session: *const ChiffSession,
    json: *const c_char,
    out: *mut *mut ChiffPlans,
    place: *mut ChiffErrorPlace,
    read: impl FnOnce(&str) -> Result<Vec<Track>, (Option<usize>, ReadError)>,
) -> c_int {
    let mut at = UNKNOWN;
    let code = if out.is_null() {
        fail(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into())
    } else {
        // SAFETY: out is not null and writable, by the contract.
        unsafe { out.write(ptr::null_mut()) };
        let planned = guarded(|| {
            // SAFETY: by the contract.
            let json = unsafe { text(json, "json") }?;
            // SAFETY: null or live, by the contract.
            let Some(ChiffSession { session, data }) = (unsafe { session.as_ref() }) else {
                return Err(Failure(CHIFF_ERROR_NULL_ARGUMENT, "session is NULL".into()));
            };
            let tracks = read(json).map_err(|(track, e)| unread(track, &e, &mut at))?;
            let plans = session.plan_all(&tracks).map_err(|e| {
                at = place_of(&e);
                Failure(code_of(inner(&e)), e.to_string())
            })?;
            let json = plans_json(&plans)?;
            Ok(ChiffPlans {
                plans,
                data: data.clone(),
                json,
            })
        });
        match planned {
            Ok(plans) => {
                // SAFETY: as above.
                unsafe { out.write(Box::into_raw(Box::new(plans))) };
                CHIFF_OK
            }
            Err(code) => code,
        }
    };
    if !place.is_null() {
        // SAFETY: not null and writable, by the contract.
        unsafe { place.write(if code == CHIFF_OK { UNKNOWN } else { at }) };
    }
    code
}

/// The failure of `e`, reading track `track`, its place put into `at` where
/// known.
pub(crate) fn unread(track: Option<usize>, e: &ReadError, at: &mut ChiffErrorPlace) -> Failure {
    match e {
        ReadError::Json(_) => Failure(CHIFF_ERROR_BAD_JSON, e.to_string()),
        ReadError::Key { at: event, .. } => {
            *at = ChiffErrorPlace {
                track: track.unwrap_or(usize::MAX),
                event: event.unwrap_or(usize::MAX),
            };
            Failure(CHIFF_ERROR_INVALID_KEY, e.to_string())
        }
    }
}

/// The error `InTrack` wraps, or `error` itself.
fn inner(error: &Error) -> &Error {
    match error {
        Error::InTrack { error, .. } => inner(error),
        error => error,
    }
}

/// Where `error` of planning lies: `InTrack`'s track, the event its
/// `at` names.
pub(crate) fn place_of(error: &Error) -> ChiffErrorPlace {
    let track = match error {
        Error::InTrack { track, .. } => *track,
        _ => usize::MAX,
    };
    let event = match inner(error) {
        Error::InvalidPitch { at, .. }
        | Error::InvalidLength { at, .. }
        | Error::InvalidOnset { at, .. }
        | Error::InvalidEmphasis { at }
        | Error::InvalidSpread { at }
        | Error::InvalidVowel { at }
        | Error::InvalidKey { at, .. }
        | Error::InvalidGain { at, .. } => *at,
        Error::InvalidStart { at, .. }
        | Error::InvalidWeight { at, .. }
        | Error::InvalidEvent { at } => Some(*at),
        _ => None,
    };
    ChiffErrorPlace {
        track,
        event: event.unwrap_or(usize::MAX),
    }
}

/// The plans as JSON, NUL-terminated UTF-8, owned by `plans`; null for
/// null. Leaves the last error as it is.
///
/// # Safety
///
/// `plans` is null or a live plans handle of `chiff_plan` or
/// `chiff_plan_all`; the result is valid until it is freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_plans_json(plans: *const ChiffPlans) -> *const c_char {
    // SAFETY: null or live, by the contract above.
    unsafe { plans.as_ref() }.map_or(ptr::null(), |plans| plans.json.as_ptr())
}

/// Clip `clip` of track `track` of plans, and what it renders with.
pub(crate) struct PlannedClip<'a> {
    clip: &'a Clip,
    pub(crate) sample_rate: u32,
    data: &'a Data,
}

impl PlannedClip<'_> {
    /// # Safety
    ///
    /// `plans` is null or a live plans handle while the result is used.
    pub(crate) unsafe fn of<'a>(
        plans: *const ChiffPlans,
        track: usize,
        clip: usize,
    ) -> Result<PlannedClip<'a>, Failure> {
        // SAFETY: null or live, by the contract above.
        let Some(plans) = (unsafe { plans.as_ref() }) else {
            return Err(Failure(CHIFF_ERROR_NULL_ARGUMENT, "plans is NULL".into()));
        };
        let count = plans.plans.len();
        let plan = plans.plans.get(track).ok_or_else(|| {
            Failure(
                CHIFF_ERROR_INVALID_INDEX,
                format!("track {track} of {count}"),
            )
        })?;
        let clips = plan.clips().len();
        let clip = plan.clips().get(clip).ok_or_else(|| {
            Failure(
                CHIFF_ERROR_INVALID_INDEX,
                format!("clip {clip} of {clips} in track {track}"),
            )
        })?;
        Ok(PlannedClip {
            clip,
            sample_rate: plan.sample_rate(),
            data: &plans.data,
        })
    }

    /// Its samples, as many as planned.
    pub(crate) fn render(&self) -> Result<Vec<f32>, Failure> {
        let samples = Renderer::new(self.sample_rate)
            .map(|renderer| renderer.with_data(self.data.clone()))
            .and_then(|mut renderer| renderer.render_clip(self.clip))
            .map_err(|e| Failure(code_of(&e), e.to_string()))?
            .samples;
        assert_eq!(
            samples.len(),
            self.clip.samples(),
            "a clip renders to its samples"
        );
        Ok(samples)
    }
}

/// Estimates into `out` how loud track `track` of `plans` is, in LUFS over
/// its loudest 400 ms.
///
/// # Safety
///
/// `plans` is null or a live plans handle; `out` is null or points to a
/// `double` writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_plan_loudness(
    plans: *const ChiffPlans,
    track: usize,
    out: *mut f64,
) -> c_int {
    let loudness = guarded(|| {
        // SAFETY: null or live, by the contract above.
        let Some(plans) = (unsafe { plans.as_ref() }) else {
            return Err(Failure(CHIFF_ERROR_NULL_ARGUMENT, "plans is NULL".into()));
        };
        if out.is_null() {
            return Err(Failure(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into()));
        }
        let count = plans.plans.len();
        let plan = plans.plans.get(track).ok_or_else(|| {
            Failure(
                CHIFF_ERROR_INVALID_INDEX,
                format!("track {track} of {count}"),
            )
        })?;
        Ok(plan.loudness())
    });
    match loudness {
        Ok(loudness) => {
            // SAFETY: not null and writable, by the contract above.
            unsafe { out.write(loudness) };
            CHIFF_OK
        }
        Err(code) => code,
    }
}

/// Renders clip `clip` of track `track` of `plans` into `buf`, exactly
/// its `samples` floats long (`len`).
///
/// # Safety
///
/// - `plans` is null or a live plans handle.
/// - `buf` is null or points to `len` floats writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_render_clip(
    plans: *const ChiffPlans,
    track: usize,
    clip: usize,
    buf: *mut f32,
    len: usize,
) -> c_int {
    let rendered = guarded(|| {
        // SAFETY: null or live, by the contract above.
        let planned = unsafe { PlannedClip::of(plans, track, clip) }?;
        let count = planned.clip.samples();
        if len != count {
            return Err(Failure(
                CHIFF_ERROR_INVALID_BUFFER,
                format!("buffer of {len} for a clip of {count} samples"),
            ));
        }
        if buf.is_null() && len > 0 {
            return Err(Failure(CHIFF_ERROR_NULL_ARGUMENT, "buf is NULL".into()));
        }
        let samples = planned.render()?;
        if len > 0 {
            // SAFETY: buf holds len floats, by the contract above.
            unsafe { ptr::copy_nonoverlapping(samples.as_ptr(), buf, len) };
        }
        Ok(())
    });
    rendered.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Frees plans of `chiff_plan` or `chiff_plan_all`; nothing for null.
///
/// # Safety
///
/// `plans` is null or what a planning call put into its `out`, not
/// freed since, and no call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_plans_free(plans: *mut ChiffPlans) {
    if !plans.is_null() {
        // SAFETY: a box a planning call released, by the contract above.
        drop(unsafe { Box::from_raw(plans) });
    }
}

#[derive(Serialize)]
struct PlanJson<'a> {
    sample_rate: u32,
    samples: u64,
    held: u64,
    clips: Vec<ClipJson<'a>>,
    placements: Vec<PlacementJson>,
    fade_out: Option<FadeJson>,
    /// Null where nothing sounds.
    loudness: Option<f64>,
}

#[derive(Serialize)]
struct ClipJson<'a> {
    id: &'a str,
    samples: usize,
    keep: bool,
}

#[derive(Serialize)]
struct PlacementJson {
    clip: usize,
    at: u64,
    skip: SkipJson,
    count: usize,
    gain: f64,
    level: f64,
    glides: Vec<GlideJson>,
    fade_out: usize,
    goes_on: Option<GoesOnJson>,
    release: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum SkipJson {
    At(usize),
    RisingFrom { from: usize, within: usize },
}

#[derive(Serialize)]
struct GlideJson {
    at: i64,
    over: usize,
    to: f64,
}

#[derive(Serialize)]
struct GoesOnJson {
    clip: usize,
    from: usize,
    over: usize,
}

#[derive(Serialize)]
struct FadeJson {
    from: u64,
    over: u64,
}

/// `plans` as a JSON array, numbers shortest round-trip.
fn plans_json(plans: &[Plan]) -> Result<CString, Failure> {
    let other = |what: &str| Failure(CHIFF_ERROR_OTHER, format!("{what} not written as JSON"));
    let plans = plans
        .iter()
        .map(|plan| {
            let placements = plan
                .placements()
                .iter()
                .map(|p| {
                    let skip = match p.skip {
                        Skip::At(at) => SkipJson::At(at),
                        Skip::RisingFrom { from, within } => SkipJson::RisingFrom { from, within },
                        _ => return Err(other("a skip")),
                    };
                    Ok(PlacementJson {
                        clip: p.clip,
                        at: p.at,
                        skip,
                        count: p.count,
                        gain: p.gain,
                        level: p.level,
                        glides: p
                            .glides
                            .iter()
                            .map(|g| GlideJson {
                                at: g.at,
                                over: g.over,
                                to: g.to,
                            })
                            .collect(),
                        fade_out: p.fade_out,
                        goes_on: p.goes_on.map(|on| GoesOnJson {
                            clip: on.clip,
                            from: on.from,
                            over: on.over,
                        }),
                        release: p.release,
                    })
                })
                .collect::<Result<_, _>>()?;
            Ok(PlanJson {
                sample_rate: plan.sample_rate(),
                samples: plan.samples(),
                held: plan.held(),
                clips: plan
                    .clips()
                    .iter()
                    .map(|clip| ClipJson {
                        id: clip.id().as_str(),
                        samples: clip.samples(),
                        keep: clip.keep(),
                    })
                    .collect(),
                placements,
                fade_out: plan.fade_out().map(|fade| FadeJson {
                    from: fade.from,
                    over: fade.over,
                }),
                loudness: Some(plan.loudness()).filter(|loudness| loudness.is_finite()),
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let json = serde_json::to_string(&plans).map_err(|e| other(&e.to_string()))?;
    CString::new(json).map_err(|_| other("a NUL"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::last_error;
    use crate::{
        CHIFF_ERROR_INVALID_A4, CHIFF_ERROR_INVALID_EVENT, CHIFF_ERROR_INVALID_GAIN,
        CHIFF_ERROR_INVALID_LENGTH, CHIFF_ERROR_INVALID_SAMPLE_RATE, CHIFF_ERROR_INVALID_START,
        CHIFF_ERROR_INVALID_TEMPO_FACTOR, CHIFF_ERROR_INVALID_TUNING, CHIFF_ERROR_INVALID_WEIGHT,
        CHIFF_ERROR_UNSUPPORTED,
    };
    use serde_json::Value;

    const PIECE: &str = include_str!("../fixtures/piece.json");
    const MIXED: &str = include_str!("../fixtures/piece.txt");

    /// The piece's session and tracks, as JSON each.
    fn piece() -> (String, String) {
        let piece: Value = serde_json::from_str(PIECE).unwrap();
        (piece["session"].to_string(), piece["tracks"].to_string())
    }

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    fn new_session(json: &str) -> *mut ChiffSession {
        let mut session = ptr::dangling_mut();
        // SAFETY: a C string, null data, a local.
        let code = unsafe { chiff_session_new(c(json).as_ptr(), ptr::null(), &mut session) };
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        session
    }

    /// chiff_plan_all of `tracks` under `session`, or chiff_plan of the
    /// track `tracks` if `one`.
    fn plan(
        session: *const ChiffSession,
        tracks: &str,
        one: bool,
    ) -> (c_int, *mut ChiffPlans, ChiffErrorPlace) {
        let (mut plans, mut place) = (ptr::dangling_mut(), ChiffErrorPlace { track: 7, event: 7 });
        let json = c(tracks);
        // SAFETY: a live session or null, a C string, locals.
        let code = unsafe {
            if one {
                chiff_plan(session, json.as_ptr(), &mut plans, &mut place)
            } else {
                chiff_plan_all(session, json.as_ptr(), &mut plans, &mut place)
            }
        };
        (code, plans, place)
    }

    fn json_of(plans: *const ChiffPlans) -> Value {
        // SAFETY: a live handle's JSON, NUL-terminated.
        let json = unsafe { CStr::from_ptr(chiff_plans_json(plans)) };
        serde_json::from_str(json.to_str().unwrap()).unwrap()
    }

    fn render(
        plans: *const ChiffPlans,
        track: usize,
        clip: usize,
        len: usize,
    ) -> (c_int, Vec<f32>) {
        let mut buf = vec![f32::NAN; len];
        // SAFETY: a live handle, a buffer of len floats.
        let code = unsafe { chiff_render_clip(plans, track, clip, buf.as_mut_ptr(), len) };
        (code, buf)
    }

    fn bits(samples: &[f32]) -> Vec<u32> {
        samples.iter().map(|s| s.to_bits()).collect()
    }

    /// The Rust API's plans of the piece, and their clips rendered.
    fn rust_plans() -> (Vec<Plan>, Vec<Vec<Vec<f32>>>) {
        let (session_json, tracks) = piece();
        let session = crate::request::track::session(&session_json, Data::default())
            .unwrap_or_else(|_| panic!("the piece's session"));
        let plans = session.plan_all(&parse_tracks(&tracks).unwrap()).unwrap();
        let mut renderer = session.renderer();
        let clips = plans
            .iter()
            .map(|plan| {
                plan.clips()
                    .iter()
                    .map(|clip| renderer.render_clip(clip).unwrap().samples)
                    .collect()
            })
            .collect();
        (plans, clips)
    }

    #[test]
    fn estimates_nothing_for_silence_and_refuses_what_is_not_there() {
        let session = new_session("{\"sample_rate\": 48000}");
        let track = "{\"instrument\": {\"harp\": {}}, \"style\": \"melody\", \"events\": []}";
        let (code, plans, _) = plan(session, track, true);
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        assert!(json_of(plans)[0]["loudness"].is_null());
        let mut out = 1.0;
        // SAFETY: live handles, nulls and a local; each handle freed once.
        unsafe {
            for (plans, track, out, want) in [
                (
                    plans.cast_const(),
                    1,
                    &raw mut out,
                    CHIFF_ERROR_INVALID_INDEX,
                ),
                (plans, 0, ptr::null_mut(), CHIFF_ERROR_NULL_ARGUMENT),
                (ptr::null(), 0, &raw mut out, CHIFF_ERROR_NULL_ARGUMENT),
            ] {
                assert_eq!(chiff_plan_loudness(plans, track, out), want);
            }
            assert_eq!(out, 1.0);
            assert_eq!(chiff_plan_loudness(plans, 0, &mut out), CHIFF_OK);
            chiff_plans_free(plans);
            chiff_session_free(session);
        }
        assert_eq!(out, f64::NEG_INFINITY);
    }

    #[test]
    fn plans_a_piece_through_json_as_the_rust_api_bit_for_bit() {
        let (session_json, tracks) = piece();
        let session = new_session(&session_json);
        let (code, plans, place) = plan(session, &tracks, false);
        assert_eq!((code, place), (CHIFF_OK, UNKNOWN), "{}", last_error());
        // SAFETY: made above; its plans stay.
        unsafe { chiff_session_free(session) };
        let (expected, rendered) = rust_plans();
        let got = json_of(plans);
        let got = got.as_array().unwrap();
        assert_eq!(got.len(), expected.len());
        let u = |v: &Value| v.as_u64().unwrap();
        let f = |v: &Value| v.as_f64().unwrap().to_bits();
        let (mut rising, mut glides, mut going_on) = (0, 0, 0);
        for (t, (plan, json)) in expected.iter().zip(got).enumerate() {
            assert_eq!(u(&json["sample_rate"]), u64::from(plan.sample_rate()));
            assert_eq!(u(&json["samples"]), plan.samples());
            assert_eq!(u(&json["held"]), plan.held());
            assert_eq!(f(&json["loudness"]), plan.loudness().to_bits());
            let mut loudness = 0.0;
            // SAFETY: live plans and a local.
            let code = unsafe { chiff_plan_loudness(plans, t, &mut loudness) };
            assert_eq!((code, loudness), (CHIFF_OK, plan.loudness()));
            let fade = plan.fade_out().map(|fade| (fade.from, fade.over));
            let json_fade = (!json["fade_out"].is_null())
                .then(|| (u(&json["fade_out"]["from"]), u(&json["fade_out"]["over"])));
            assert_eq!(json_fade, fade, "track {t}");
            let clips = json["clips"].as_array().unwrap();
            assert_eq!(clips.len(), plan.clips().len());
            for (i, (clip, json)) in plan.clips().iter().zip(clips).enumerate() {
                assert_eq!(json["id"], clip.id().as_str());
                assert_eq!(u(&json["samples"]), clip.samples() as u64);
                assert_eq!(json["keep"], clip.keep());
                let (code, samples) = render(plans, t, i, clip.samples());
                assert_eq!(code, CHIFF_OK, "{}", last_error());
                assert_eq!(bits(&samples), bits(&rendered[t][i]), "track {t} clip {i}");
            }
            let placements = json["placements"].as_array().unwrap();
            assert_eq!(placements.len(), plan.placements().len());
            for (p, json) in plan.placements().iter().zip(placements) {
                let skip = match p.skip {
                    Skip::At(at) => serde_json::json!({ "at": at }),
                    Skip::RisingFrom { from, within } => {
                        rising += 1;
                        serde_json::json!({ "rising_from": { "from": from, "within": within } })
                    }
                    _ => unreachable!(),
                };
                assert_eq!(json["skip"], skip);
                assert_eq!(json["release"], p.release);
                let fields = [
                    &json["clip"],
                    &json["at"],
                    &json["count"],
                    &json["fade_out"],
                ];
                assert_eq!(
                    fields.map(u),
                    [p.clip as u64, p.at, p.count as u64, p.fade_out as u64]
                );
                assert_eq!(
                    [f(&json["gain"]), f(&json["level"])],
                    [p.gain.to_bits(), p.level.to_bits()]
                );
                let json_glides: Vec<_> = json["glides"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|g| (g["at"].as_i64().unwrap(), u(&g["over"]), f(&g["to"])))
                    .collect();
                let rust_glides: Vec<_> = p
                    .glides
                    .iter()
                    .map(|g| (g.at, g.over as u64, g.to.to_bits()))
                    .collect();
                assert_eq!(json_glides, rust_glides);
                glides += rust_glides.len();
                let json_on = (!json["goes_on"].is_null()).then(|| {
                    let on = &json["goes_on"];
                    [u(&on["clip"]), u(&on["from"]), u(&on["over"])]
                });
                let on = p
                    .goes_on
                    .map(|on| [on.clip, on.from, on.over].map(|n| n as u64));
                assert_eq!(json_on, on);
                going_on += usize::from(on.is_some());
            }
        }
        assert!(
            rising > 0 && glides > 0 && going_on > 0,
            "{rising} rising, {glides} glides, {going_on} going on"
        );
        assert!(expected.iter().any(|plan| plan.fade_out().is_some()));
        // SAFETY: made above, not freed since.
        unsafe { chiff_plans_free(plans) };
    }

    /// A track's notes ending as its instrument lets them go: a placement
    /// marked for each, its clip rendered from the plans as by the request
    /// for the release alone.
    #[test]
    fn plans_and_renders_releases() {
        let session = new_session(r#"{"sample_rate": 48000}"#);
        let (code, plans, _) = plan(
            session,
            r#"{"instrument": {"harpsichord": {}}, "style": "melody", "note_end": "release",
                "events": [{"note": {"pitch": {"key": 69}, "start": 0, "length": 250000}}]}"#,
            true,
        );
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        let json = &json_of(plans)[0];
        let field = |name: &str| {
            let placements = json["placements"].as_array().unwrap();
            placements
                .iter()
                .map(|p| p[name].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(field("release"), [false, true]);
        assert_eq!(field("at"), [0, 12_000]);
        let samples = json["clips"][1]["samples"].as_u64().unwrap() as usize;
        let (code, got) = render(plans, 0, 1, samples);
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        let request = crate::request::parse(
            r#"{"release": {"instrument": {"harpsichord": {}}, "hz": 440, "length": 250000}}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let alone = Renderer::new(48_000).unwrap().render(&request.sound);
        assert_eq!(bits(&got), bits(&alone.unwrap().samples));
        // SAFETY: made above, not freed since.
        unsafe {
            chiff_plans_free(plans);
            chiff_session_free(session);
        }
    }

    /// The mix of `plan` by the formula of `chiff::Plan`.
    fn mix(plan: &Plan, clips: &[Vec<f32>]) -> Vec<f32> {
        let clips: Vec<&[f32]> = clips.iter().map(Vec::as_slice).collect();
        chiff::__mix_span(
            plan.placements(),
            plan.fade_out(),
            &clips,
            0,
            plan.samples(),
        )
    }

    /// FNV-1a 64 of the samples' bits, little-endian.
    fn fnv(samples: &[f32]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }

    /// The piece's Rust plans mixed, as `fixtures/piece.txt` holds them for
    /// the Dart test (`dart/test/plan_test.dart`) to mix its plans of the
    /// same JSON against: the samples listed within 2^-20. After a change of
    /// sound that is meant, `CHIFF_WRITE_FIXTURES=1` writes the file anew.
    #[test]
    fn mixes_the_piece_as_its_fixture() {
        let (plans, clips) = rust_plans();
        let mut text = String::from(
            "# The tracks of piece.json planned by chiff's Rust API and mixed by the\n\
             # formula of chiff::Plan; written by the chiff-c test\n\
             # mixes_the_piece_as_its_fixture on Linux x64.\n\
             # track index clips placements count fnv-hash first-16 middle-from\n\
             # middle-16 last-16 (f32 bits)\n",
        );
        for (t, (plan, clips)) in plans.iter().zip(&clips).enumerate() {
            let out = mix(plan, clips);
            let hex = |s: &[f32]| {
                s.iter()
                    .map(|x| format!(" {:08x}", x.to_bits()))
                    .collect::<String>()
            };
            let middle = out.len() / 2;
            text += &format!(
                "track {t} {} {} {} {:016x}{} {middle}{}{}\n",
                plan.clips().len(),
                plan.placements().len(),
                out.len(),
                fnv(&out),
                hex(&out[..16]),
                hex(&out[middle..middle + 16]),
                hex(&out[out.len() - 16..]),
            );
        }
        if std::env::var_os("CHIFF_WRITE_FIXTURES").is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/piece.txt");
            std::fs::write(path, &text).unwrap();
            return;
        }
        let fields = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let lines = |text: &str| {
            text.lines()
                .filter(|l| !l.starts_with('#'))
                .map(fields)
                .collect::<Vec<_>>()
        };
        let (got, want) = (lines(&text), lines(MIXED));
        assert_eq!(got.len(), want.len());
        for (got, want) in got.iter().zip(&want) {
            assert_eq!(got[..5], want[..5]);
            for (g, w) in got.iter().zip(want).skip(6) {
                let f = |s: &str| f64::from(f32::from_bits(u32::from_str_radix(s, 16).unwrap()));
                assert!(
                    (f(g) - f(w)).abs() <= 1.0 / f64::from(1 << 20),
                    "{g} against {w}"
                );
            }
        }
    }

    #[test]
    fn fails_with_the_code_message_and_place_of_the_error() {
        let session = new_session(r#"{"sample_rate": 24000}"#);
        let harp = r#"{"instrument": {"harp": {}}, "style": "strums", "events": [
            {"note": {"pitch": {"key": 60}, "start": 0, "length": 100000}}]}"#;
        let with = |event: &str| {
            format!(
                r#"{{"instrument": {{"flute": {{}}}}, "style": "melody", "events": [
                {{"note": {{"pitch": {{"key": 60}}, "start": 0, "length": 100000}}}}, {event}]}}"#
            )
        };
        let note = |fields: &str| {
            with(&format!(
                r#"{{"note": {{"pitch": {{"key": 62}}, "start": 200000, "length": 100000{fields}}}}}"#
            ))
        };
        let none = usize::MAX;
        let cases = [
            (
                "[".to_owned(),
                CHIFF_ERROR_BAD_JSON,
                "expected",
                (none, none),
            ),
            (
                note(r#", "tempo": 1"#),
                CHIFF_ERROR_BAD_JSON,
                "unknown field",
                (none, none),
            ),
            (
                note("").replace(r#"{"key": 62}"#, r#"{"key": 128}"#),
                CHIFF_ERROR_INVALID_KEY,
                "key 128",
                (1, 1),
            ),
            (
                note("").replace("200000", "-1"),
                CHIFF_ERROR_INVALID_START,
                "track 1: start -1",
                (1, 1),
            ),
            (
                note(r#", "gain_db": 49"#),
                CHIFF_ERROR_INVALID_GAIN,
                "invalid gain 49",
                (1, 1),
            ),
            (
                note("").replace(r#""melody","#, r#""melody", "gain_db": 49,"#),
                CHIFF_ERROR_INVALID_GAIN,
                "invalid gain 49",
                (1, none),
            ),
            (
                note(r#", "emphasis": 2"#),
                crate::CHIFF_ERROR_INVALID_EMPHASIS,
                "emphasis",
                (1, 1),
            ),
            (
                note(r#", "weight": 2"#),
                CHIFF_ERROR_INVALID_WEIGHT,
                "weight 2",
                (1, 1),
            ),
            (
                note("").replace("200000, \"length\": 100000", "200000, \"length\": 0"),
                CHIFF_ERROR_INVALID_LENGTH,
                "invalid length 0",
                (1, 1),
            ),
            (
                note(r#", "phone": {"vowel": {"formants": {"f1": 900, "f2": 400}}}"#).replace(
                    r#"{"flute": {}}"#,
                    r#"{"voice": {"singer": {"base": "female", "persona": 3}}}"#,
                ),
                crate::CHIFF_ERROR_INVALID_VOWEL,
                "vowel",
                (1, 1),
            ),
            (
                note(r#", "phone": "hum""#),
                CHIFF_ERROR_UNSUPPORTED,
                "not supported",
                (1, none),
            ),
            (
                with(r#"{"chord": {"pitches": [{"key": 62}], "start": 200000, "length": 100000}}"#),
                CHIFF_ERROR_INVALID_EVENT,
                "event at 1",
                (1, 1),
            ),
            (
                note("").replace(
                    r#""melody","#,
                    r#"{"harmony": {"lead": "none"}}, "tempo_factor": 0,"#,
                ),
                CHIFF_ERROR_INVALID_TEMPO_FACTOR,
                "invalid tempo factor 0",
                (1, none),
            ),
            (
                with(
                    r#"{"chord": {"pitches": [{"key": 62}], "start": 200000, "length": 100000,
                    "accent": {"index": 0, "boost_db": 1}}}"#,
                )
                .replace(r#""melody""#, r#"{"harmony": {"lead": "highest"}}"#),
                CHIFF_ERROR_UNSUPPORTED,
                "not supported",
                (1, none),
            ),
        ];
        for (track, code, message, place) in cases {
            let (got, plans, at) = plan(session, &format!("[{harp}, {track}]"), false);
            assert_eq!(got, code, "{track}: {}", last_error());
            assert!(last_error().contains(message), "{track}: {}", last_error());
            assert_eq!((at.track, at.event), place, "{track}");
            assert!(plans.is_null());
            if place.0 == 1 {
                let (got, plans, at) = plan(session, &track, true);
                assert_eq!((got, (at.track, at.event)), (code, (0, place.1)), "{track}");
                assert!(plans.is_null());
            }
        }
        // SAFETY: made above.
        unsafe { chiff_session_free(session) };
        let high = new_session(r#"{"sample_rate": 24000, "a4_hz": 1000}"#);
        let (got, _, at) = plan(high, &format!("[{harp}]"), false);
        assert_eq!(
            (got, at),
            (CHIFF_ERROR_INVALID_A4, UNKNOWN),
            "{}",
            last_error()
        );
        // SAFETY: made above.
        unsafe { chiff_session_free(high) };
    }

    #[cfg(feature = "organ")]
    #[test]
    fn plans_keep_the_organ_data_of_their_session() {
        let mut session = ptr::dangling_mut();
        let json = c(r#"{"sample_rate": 24000}"#);
        // SAFETY: a C string, the organ's data, a local.
        let code =
            unsafe { chiff_session_new(json.as_ptr(), crate::chiff_organ_data(), &mut session) };
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        let track = r#"{"instrument": {"organ": {}}, "style": "single", "events": [
            {"note": {"pitch": {"key": 60}, "start": 0, "length": 30000}}]}"#;
        let (code, plans, _) = plan(session, track, true);
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        // SAFETY: made above; its plans stay.
        unsafe { chiff_session_free(session) };
        let samples = json_of(plans)[0]["clips"][0]["samples"].as_u64().unwrap() as usize;
        let (code, _) = render(plans, 0, 0, samples);
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        // SAFETY: a live handle.
        unsafe { chiff_plans_free(plans) };
    }

    #[test]
    fn refuses_null_arguments_indices_past_the_plans_and_wrong_buffers() {
        let tone = r#"{"sample_rate": 24000}"#;
        let (mut session, json) = (ptr::dangling_mut(), c(tone));
        // SAFETY: null or C strings, locals; a dangling data pointer is
        // refused before it is read.
        unsafe {
            assert_eq!(
                chiff_session_new(ptr::null(), ptr::null(), &mut session),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert!(session.is_null());
            assert_eq!(
                chiff_session_new(json.as_ptr(), ptr::null(), ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "out is NULL");
            assert_eq!(
                chiff_session_new(json.as_ptr(), ptr::dangling(), &mut session),
                CHIFF_ERROR_INVALID_DATA
            );
            assert_eq!(
                chiff_session_new(c("{").as_ptr(), ptr::null(), &mut session),
                CHIFF_ERROR_BAD_JSON
            );
            assert_eq!(
                chiff_session_new(
                    c(r#"{"sample_rate": 4000}"#).as_ptr(),
                    ptr::null(),
                    &mut session
                ),
                CHIFF_ERROR_INVALID_SAMPLE_RATE
            );
            let scala =
                c(r#"{"sample_rate": 24000, "tuning": {"table": {"scala": {"scl": "x"}}}}"#);
            assert_eq!(
                chiff_session_new(scala.as_ptr(), ptr::null(), &mut session),
                CHIFF_ERROR_INVALID_TUNING
            );
            assert!(session.is_null());
            chiff_session_free(ptr::null_mut());
            chiff_plans_free(ptr::null_mut());
            assert!(chiff_plans_json(ptr::null()).is_null());
        }
        let track = r#"{"instrument": {"plain_tone": {}}, "style": "single", "events": [
            {"note": {"pitch": {"key": 69}, "start": 0, "length": 1000}}]}"#;
        let (code, _, place) = plan(ptr::null(), track, true);
        assert_eq!((code, place), (CHIFF_ERROR_NULL_ARGUMENT, UNKNOWN));
        assert_eq!(last_error(), "session is NULL");
        let session = new_session(tone);
        let (mut plans, track) = (ptr::dangling_mut(), c(track));
        // SAFETY: a live session, a C string, null out and place.
        unsafe {
            assert_eq!(
                chiff_plan(session, ptr::null(), &mut plans, ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert!(plans.is_null());
            assert_eq!(
                chiff_plan(session, track.as_ptr(), ptr::null_mut(), ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(
                chiff_plan(session, track.as_ptr(), &mut plans, ptr::null_mut()),
                CHIFF_OK
            );
            chiff_session_free(session);
        }
        assert_eq!(last_error(), "");
        let samples = json_of(plans)[0]["clips"][0]["samples"].as_u64().unwrap() as usize;
        assert_eq!(samples, 984);
        for (track, clip, len, code, message) in [
            (0, 0, samples, CHIFF_OK, ""),
            (1, 0, samples, CHIFF_ERROR_INVALID_INDEX, "track 1 of 1"),
            (
                0,
                1,
                samples,
                CHIFF_ERROR_INVALID_INDEX,
                "clip 1 of 1 in track 0",
            ),
            (
                0,
                0,
                samples + 1,
                CHIFF_ERROR_INVALID_BUFFER,
                "buffer of 985 for a clip of 984 samples",
            ),
        ] {
            let (got, buf) = render(plans, track, clip, len);
            assert_eq!((got, last_error()), (code, message.to_owned()));
            assert_eq!(buf.iter().all(|s| s.is_nan()), code != CHIFF_OK);
        }
        // SAFETY: a live handle, then null.
        unsafe {
            assert_eq!(
                chiff_render_clip(plans, 0, 0, ptr::null_mut(), samples),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(
                chiff_render_clip(ptr::null(), 0, 0, ptr::null_mut(), 0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            chiff_plans_free(plans);
        }
    }
}
