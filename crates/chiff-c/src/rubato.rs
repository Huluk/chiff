//! A rubato through C: made from one track, played by all that share its
//! beat.

use std::ffi::{c_char, c_int};

use chiff::{
    Micros,
    improvise::{self, Rubato},
};

use crate::plans::{ChiffErrorPlace, UNKNOWN, text, unread};
use crate::request::track::{parse_rubato_style, parse_track};
use crate::timeline::make;
use crate::{CHIFF_ERROR_BAD_JSON, Failure};

/// Where time is stretched: `chiff::improvise::Rubato`.
pub struct ChiffRubato(pub(crate) Rubato);

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<ChiffRubato>();
};

/// Makes a rubato from the notes of the track `json` describes, played as
/// `style` says, into `out`.
///
/// # Safety
///
/// - `json` and `style` are null or point to NUL-terminated strings that
///   stay unchanged during the call.
/// - `out` is null or points to a `ChiffRubato *` writable during the
///   call; `place` is null or points to a writable `ChiffErrorPlace`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_rubato_new(
    json: *const c_char,
    style: *const c_char,
    out: *mut *mut ChiffRubato,
    place: *mut ChiffErrorPlace,
) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    let code = unsafe {
        make(out, || {
            let style = parse_rubato_style(text(style, "style")?)
                .map_err(|e| Failure(CHIFF_ERROR_BAD_JSON, format!("style: {e}")))?;
            let track =
                parse_track(text(json, "json")?).map_err(|e| unread(Some(0), &e, &mut wrong))?;
            Ok(ChiffRubato(improvise::rubato(&track, style)))
        })
    };
    if !place.is_null() {
        // SAFETY: not null and writable, by the contract.
        unsafe { place.write(wrong) };
    }
    code
}

/// When what is written at `time` µs is played; `time` for null.
///
/// # Safety
///
/// `rubato` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_rubato_at(rubato: *const ChiffRubato, time: i64) -> i64 {
    // SAFETY: null or live, by the contract above.
    unsafe { rubato.as_ref() }.map_or(time, |rubato| rubato.0.at(Micros(time)).0)
}

/// Frees a rubato; nothing for null. Tracks added in it stay.
///
/// # Safety
///
/// `rubato` is null or what `chiff_rubato_new` put into its `out`, not
/// freed since, and no call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_rubato_free(rubato: *mut ChiffRubato) {
    if !rubato.is_null() {
        // SAFETY: a box chiff_rubato_new released, by the contract above.
        drop(unsafe { Box::from_raw(rubato) });
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::ptr;

    use chiff::{Part, Session, Timeline, improvise::RubatoStyle};

    use super::*;
    use crate::plans::{ChiffSession, chiff_session_free, chiff_session_new};
    use crate::tests::last_error;
    use crate::timeline::{
        ChiffTimeline, chiff_timeline_add_track, chiff_timeline_free, chiff_timeline_measure,
        chiff_timeline_new, chiff_timeline_render_next, chiff_timeline_samples,
    };
    use crate::{CHIFF_ERROR_INVALID_KEY, CHIFF_ERROR_NULL_ARGUMENT, CHIFF_OK};

    const RATE: u32 = 24_000;

    const MELODY: &str = r#"{"instrument": {"harp": {}}, "style": "melody", "seed": 2, "events": [
        {"note": {"pitch": {"key": 60}, "start": 0, "length": 400000, "weight": 1}},
        {"note": {"pitch": {"key": 64}, "start": 400000, "length": 400000}},
        {"note": {"pitch": {"key": 67}, "start": 800000, "length": 1200000, "weight": 1}},
        {"note": {"pitch": {"key": 65}, "start": 2000000, "length": 400000}},
        {"note": {"pitch": {"key": 62}, "start": 2400000, "length": 1600000, "weight": 1}}]}"#;

    const CLICKS: &str = r#"{"instrument": {"claves": {}}, "style": "hits", "events": [
        {"hit": {"start": 800000}}, {"hit": {"start": 2400000}}]}"#;

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    fn new(json: &str, style: &str) -> (c_int, *mut ChiffRubato, ChiffErrorPlace) {
        let mut out = ptr::dangling_mut();
        let mut place = ChiffErrorPlace { track: 3, event: 3 };
        // SAFETY: C strings and locals.
        let code =
            unsafe { chiff_rubato_new(c(json).as_ptr(), c(style).as_ptr(), &mut out, &mut place) };
        (code, out, place)
    }

    #[test]
    fn moves_tracks_as_the_rust_api() {
        let tracks = [MELODY, CLICKS].map(|json| parse_track(json).ok().unwrap());
        let style = RubatoStyle::new(0.8)
            .slow_ending(false)
            .melody_lead(Micros(5_000));
        let want = improvise::rubato(&tracks[0], style);
        let (code, rubato, place) = new(
            MELODY,
            r#"{"strength": 0.8, "slow_ending": false, "melody_lead": 5000}"#,
        );
        assert_eq!((code, place), (CHIFF_OK, UNKNOWN), "{}", last_error());

        let session = Session::new(RATE).unwrap();
        let mut whole = Timeline::new(RATE).unwrap();
        for track in tracks {
            let part = Part::track(&session, &want.apply(track)).unwrap();
            whole.add(part).unwrap();
        }
        while whole.render_next(0).unwrap() {}
        let measured = whole.measure().unwrap();

        let mut session: *mut ChiffSession = ptr::null_mut();
        let mut timeline: *mut ChiffTimeline = ptr::null_mut();
        // SAFETY: C strings, live handles and locals; each handle freed once.
        unsafe {
            for time in [-5, 0, 700_000, 800_000, 2_400_000, 9_000_000] {
                assert_eq!(chiff_rubato_at(rubato, time), want.at(Micros(time)).0);
                assert_eq!(chiff_rubato_at(ptr::null(), time), time);
            }
            assert_ne!(chiff_rubato_at(rubato, 800_000), 800_000);
            let json = c(r#"{"sample_rate": 24000}"#);
            assert_eq!(
                chiff_session_new(json.as_ptr(), ptr::null(), &mut session),
                CHIFF_OK
            );
            assert_eq!(chiff_timeline_new(RATE, false, &mut timeline), CHIFF_OK);
            for json in [MELODY, CLICKS].map(c) {
                let code = chiff_timeline_add_track(
                    timeline,
                    session,
                    json.as_ptr(),
                    rubato,
                    0,
                    0.0,
                    ptr::null_mut(),
                );
                assert_eq!(code, CHIFF_OK, "{}", last_error());
            }
            chiff_rubato_free(rubato);
            chiff_session_free(session);
            assert_eq!(chiff_timeline_samples(timeline), whole.samples());
            let mut more = true;
            while more {
                assert_eq!(chiff_timeline_render_next(timeline, 0, &mut more), CHIFF_OK);
            }
            let (mut loudest, mut peak) = (0.0, 0.0);
            assert!(chiff_timeline_measure(timeline, &mut loudest, &mut peak));
            assert_eq!((loudest, peak), (measured.loudest, measured.peak));
            chiff_timeline_free(timeline);
        }
    }

    #[test]
    fn has_the_defaults_of_a_style() {
        let (code, rubato, _) = new(MELODY, r#"{"strength": 0.5}"#);
        assert_eq!(code, CHIFF_OK);
        let want = improvise::rubato(&parse_track(MELODY).ok().unwrap(), 0.5);
        // SAFETY: a live handle, freed once.
        unsafe {
            assert_eq!((*rubato).0, want);
            chiff_rubato_free(rubato);
            chiff_rubato_free(ptr::null_mut());
        }
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let bad_key = MELODY.replace("62", "300");
        let at = ChiffErrorPlace { track: 0, event: 4 };
        for (json, style, code, place) in [
            (MELODY, "{}", CHIFF_ERROR_BAD_JSON, UNKNOWN),
            (
                MELODY,
                r#"{"strength": 1, "x": 1}"#,
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
            ),
            ("{", r#"{"strength": 1}"#, CHIFF_ERROR_BAD_JSON, UNKNOWN),
            (&bad_key, r#"{"strength": 1}"#, CHIFF_ERROR_INVALID_KEY, at),
        ] {
            let (got, out, error) = new(json, style);
            assert_eq!((got, error), (code, place), "{}", last_error());
            assert!(out.is_null());
        }
        let (json, style) = (c(MELODY), c(r#"{"strength": 1}"#));
        let mut out = ptr::dangling_mut();
        // SAFETY: C strings, nulls and a local.
        unsafe {
            for (json, style, name) in [
                (json.as_ptr(), ptr::null(), "style"),
                (ptr::null(), style.as_ptr(), "json"),
            ] {
                let code = chiff_rubato_new(json, style, &mut out, ptr::null_mut());
                assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
                assert_eq!(last_error(), format!("{name} is NULL"));
                assert!(out.is_null());
            }
            assert_eq!(
                chiff_rubato_new(
                    json.as_ptr(),
                    style.as_ptr(),
                    ptr::null_mut(),
                    ptr::null_mut()
                ),
                CHIFF_ERROR_NULL_ARGUMENT
            );
        }
    }
}
