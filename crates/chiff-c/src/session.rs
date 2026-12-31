//! Sessions, what tracks are planned under, and where an error in a track
//! lies.

use std::ffi::{CStr, c_char, c_int};
use std::ptr;

use chiff::Session;
use chiff_json::Place;

use crate::{
    CHIFF_ERROR_INVALID_DATA, CHIFF_ERROR_INVALID_UTF8, CHIFF_ERROR_NULL_ARGUMENT, CHIFF_OK,
    ChiffData, ChiffSamples, Failure, data_of, fail, give, guarded,
};

/// What tracks are planned under: `chiff::Session`.
pub struct ChiffSession(pub(crate) Session);

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<ChiffSession>();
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

impl From<Place> for ChiffErrorPlace {
    fn from(place: Place) -> ChiffErrorPlace {
        ChiffErrorPlace {
            track: place.track.unwrap_or(usize::MAX),
            event: place.event.unwrap_or(usize::MAX),
        }
    }
}

/// What `f` gives as [`guarded`] does, the place of its failure put into
/// `at`.
pub(crate) fn guarded_at<T>(
    at: &mut ChiffErrorPlace,
    f: impl FnOnce() -> Result<T, Failure>,
) -> Result<T, c_int> {
    guarded(|| f().inspect_err(|failure| *at = failure.place.into()))
}

/// The NUL-terminated UTF-8 string at `json`, or the failure of a null
/// pointer (named `name`) or of bytes not UTF-8.
///
/// # Safety
///
/// `json` is null or points to a NUL-terminated string that stays
/// unchanged while the result is used.
pub(crate) unsafe fn text<'a>(json: *const c_char, name: &str) -> Result<&'a str, Failure> {
    if json.is_null() {
        return Err(Failure::new(
            CHIFF_ERROR_NULL_ARGUMENT,
            format!("{name} is NULL"),
        ));
    }
    // SAFETY: not null, NUL-terminated by the caller's promise.
    unsafe { CStr::from_ptr(json) }
        .to_str()
        .map_err(|e| Failure::new(CHIFF_ERROR_INVALID_UTF8, e.to_string()))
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
            Failure::new(
                CHIFF_ERROR_INVALID_DATA,
                "data is neither NULL nor chiff_organ_data()",
            )
        })?;
        chiff_json::session(json, data).map(ChiffSession)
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

/// Frees a session `chiff_session_new` made; nothing for null. Tracks added
/// under it stay.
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

/// Renders the track `json` describes alone, under `session`, into `out`.
///
/// # Safety
///
/// - `session` is null or live.
/// - `json` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `out` is null or points to a `ChiffSamples` writable during the call.
///   What it held before is overwritten, not freed.
/// - `place` is null or points to a writable `ChiffErrorPlace`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_render_track(
    session: *const ChiffSession,
    json: *const c_char,
    out: *mut ChiffSamples,
    place: *mut ChiffErrorPlace,
) -> c_int {
    let mut wrong = UNKNOWN;
    let rendered = || {
        // SAFETY: null or live, by the contract.
        let session = unsafe { session.as_ref() }
            .ok_or_else(|| Failure::new(CHIFF_ERROR_NULL_ARGUMENT, "session is NULL"))?;
        // SAFETY: by the contract.
        let track = chiff_json::track(unsafe { text(json, "json") }?)?;
        let rendered = session.0.render(&track);
        rendered.map_err(|e| Failure::planning(&e))
    };
    // SAFETY: by the contract.
    let code = unsafe { give(out, || guarded_at(&mut wrong, rendered)) };
    if !place.is_null() {
        // SAFETY: not null and writable, by the contract.
        unsafe { place.write(wrong) };
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::last_error;
    use crate::{
        CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_SAMPLE_RATE, CHIFF_ERROR_INVALID_TUNING,
    };
    use std::ffi::CString;

    #[test]
    fn renders_a_track() {
        let c = |json: &str| CString::new(json).unwrap();
        let track_at = |start: i64| {
            let note = |start| {
                format!(
                    r#"{{"note": {{"pitch": {{"key": 72}}, "start": {start}, "length": 100000}}}}"#
                )
            };
            c(&format!(
                r#"{{"instrument": {{"clarinet": {{}}}}, "style": "melody",
                    "events": [{}, {}]}}"#,
                note(0),
                note(start)
            ))
        };
        let good = track_at(100_000);
        let mut session = ptr::null_mut();
        let mut place = UNKNOWN;
        let mut out = ChiffSamples {
            samples: ptr::dangling_mut(),
            len: 7,
            held: 7,
            lead_in: 7,
        };
        let rate = c(r#"{"sample_rate": 24000}"#);
        // SAFETY: null or C strings and locals, the session live until freed.
        unsafe {
            assert_eq!(
                chiff_session_new(rate.as_ptr(), ptr::null(), &mut session),
                CHIFF_OK
            );
            let code = chiff_render_track(session, good.as_ptr(), &mut out, &mut place);
            assert_eq!((code, place), (CHIFF_OK, UNKNOWN));
            assert_eq!(out.held, out.lead_in + 4800);
            let track = chiff_json::track(good.to_str().unwrap()).unwrap();
            let samples = std::slice::from_raw_parts(out.samples, out.len);
            assert_eq!(samples, (*session).0.render(&track).unwrap().samples);
            crate::chiff_free(&mut out);

            let bad = track_at(-1);
            let code = chiff_render_track(session, bad.as_ptr(), &mut out, &mut place);
            assert_eq!(code, crate::CHIFF_ERROR_INVALID_START);
            assert_eq!((place.track, place.event), (0, 1));
            assert!(out.samples.is_null());
            for (session, json) in [
                (ptr::null(), good.as_ptr()),
                (&raw const *session, ptr::null()),
            ] {
                assert_eq!(
                    chiff_render_track(session, json, &mut out, ptr::null_mut()),
                    CHIFF_ERROR_NULL_ARGUMENT
                );
            }
            assert_eq!(
                chiff_render_track(session, good.as_ptr(), ptr::null_mut(), ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            chiff_session_free(session);
        }
    }

    #[test]
    fn refuses_what_makes_no_session() {
        let c = |json: &str| CString::new(json).unwrap();
        let (mut session, json) = (ptr::dangling_mut(), c(r#"{"sample_rate": 24000}"#));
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
        }
    }
}
