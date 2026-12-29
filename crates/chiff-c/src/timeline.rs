//! The timeline through C: tracks and finished audio on one time axis, rendered while it plays and read block by block.

use std::ffi::{c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::slice;
use std::sync::Arc;

use chiff::{Micros, Part, Stereo, Timeline};

use crate::rubato::ChiffRubato;
use crate::session::{ChiffErrorPlace, ChiffSession, UNKNOWN, guarded_at, text};
use crate::{CHIFF_ERROR_NULL_ARGUMENT, CHIFF_OK, Failure, fail, guarded};

mod mixer;
#[cfg(test)]
mod tests;

pub use mixer::*;

/// Mono samples at their rate, shared by the timelines and mixers they
/// sound in.
pub struct ChiffAudio(Part);

/// A piece: `chiff::Timeline`.
pub struct ChiffTimeline(Timeline);

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<ChiffAudio>();
    send_sync::<ChiffTimeline>();
    send_sync::<ChiffMixer>();
};

fn refused(error: &chiff::Error) -> Failure {
    Failure::from(error)
}

fn null(name: &str) -> Failure {
    Failure::new(CHIFF_ERROR_NULL_ARGUMENT, format!("{name} is NULL"))
}

/// Puts what `make` gives into `out` as a handle, null on failure.
///
/// # Safety
///
/// `out` is null or points to a `T *` writable during the call.
unsafe fn make<T>(out: *mut *mut T, make: impl FnOnce() -> Result<T, Failure>) -> c_int {
    // SAFETY: by the contract above.
    unsafe { make_at(out, &mut UNKNOWN.clone(), make) }
}

/// As [`make`], the place of a failure put into `at`.
///
/// # Safety
///
/// As [`make`].
pub(crate) unsafe fn make_at<T>(
    out: *mut *mut T,
    at: &mut ChiffErrorPlace,
    make: impl FnOnce() -> Result<T, Failure>,
) -> c_int {
    if out.is_null() {
        return fail(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into());
    }
    // SAFETY: not null and writable, by the contract above.
    unsafe { out.write(ptr::null_mut()) };
    match guarded_at(at, make) {
        Ok(made) => {
            // SAFETY: as above.
            unsafe { out.write(Box::into_raw(Box::new(made))) };
            CHIFF_OK
        }
        Err(code) => code,
    }
}

/// # Safety
///
/// `handle` is null or what [`make`] put into its `out`, not freed since,
/// and no call on it runs.
unsafe fn free<T>(handle: *mut T) {
    if !handle.is_null() {
        // SAFETY: a box `make` released, by the contract above.
        drop(unsafe { Box::from_raw(handle) });
    }
}

/// Copies the `len` samples at `samples`, mono at `sample_rate`, into
/// `out`.
///
/// # Safety
///
/// - `samples` is null or points to `len` floats that stay unchanged
///   during the call.
/// - `out` is null or points to a `ChiffAudio *` writable during the
///   call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_audio_new(
    samples: *const f32,
    len: usize,
    sample_rate: u32,
    out: *mut *mut ChiffAudio,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        make(out, || {
            let samples: Arc<[f32]> = if len == 0 {
                Arc::new([])
            } else if samples.is_null() {
                return Err(null("samples"));
            } else {
                slice::from_raw_parts(samples, len).into()
            };
            let part = Part::audio(samples, sample_rate).map_err(|e| refused(&e))?;
            Ok(ChiffAudio(part))
        })
    }
}

/// Frees audio; nothing for null. Timelines and mixers it sounds in keep
/// its samples.
///
/// # Safety
///
/// `audio` is null or what `chiff_audio_new` put into its `out`, not freed since, and no call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_audio_free(audio: *mut ChiffAudio) {
    // SAFETY: by the contract above.
    unsafe { free(audio) };
}

/// Makes an empty timeline at `sample_rate` into `out`, its peaks held
/// unless `unlimited`.
///
/// # Safety
///
/// `out` is null or points to a `ChiffTimeline *` writable during the
/// call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_new(
    sample_rate: u32,
    unlimited: bool,
    out: *mut *mut ChiffTimeline,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        make(out, || {
            let timeline = Timeline::new(sample_rate).map_err(|e| refused(&e))?;
            Ok(ChiffTimeline(if unlimited {
                timeline.unlimited()
            } else {
                timeline
            }))
        })
    }
}

/// Puts `timeline` in stereo: a part panned to one side is quieter by
/// `level_db` and later by `delay` µs on the other.
///
/// # Safety
///
/// `timeline` is null or live, and no other call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_stereo(
    timeline: *mut ChiffTimeline,
    level_db: f64,
    delay: i64,
) -> c_int {
    let set = guarded(|| {
        // SAFETY: null or live and used by this call alone, by the contract.
        let timeline = unsafe { timeline.as_mut() }.ok_or_else(|| null("timeline"))?;
        let stereo = Stereo::default().level_db(level_db).delay(Micros(delay));
        timeline.0 = timeline.0.clone().stereo(stereo).map_err(|e| refused(&e))?;
        Ok(())
    });
    set.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Puts `timeline` in the room of kind `kind`, `small`, `hall` or `church`,
/// `amount` of it heard; in none where `kind` is null.
///
/// # Safety
///
/// - `timeline` is null or live, and no other call on it runs.
/// - `kind` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_room(
    timeline: *mut ChiffTimeline,
    kind: *const c_char,
    amount: f64,
) -> c_int {
    let set = guarded(|| {
        // SAFETY: null or live and used by this call alone, by the contract.
        let timeline = unsafe { timeline.as_mut() }.ok_or_else(|| null("timeline"))?;
        let room = if kind.is_null() {
            None
        } else {
            // SAFETY: by the contract.
            Some(chiff_json::room(unsafe { text(kind, "kind") }?, amount)?)
        };
        timeline.0 = timeline.0.clone().room(room).map_err(|e| refused(&e))?;
        Ok(())
    });
    set.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Adds the track `json` describes, planned under `session` and not
/// rendered yet, to `timeline`, played in `rubato` if not null, its 0 at
/// `at` µs, louder by `gain_db`, at `pan`.
///
/// # Safety
///
/// - `timeline` is null or live, and no other call on it runs.
/// - `session` and `rubato` are null or live.
/// - `json` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `place` is null or points to a writable `ChiffErrorPlace`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_add_track(
    timeline: *mut ChiffTimeline,
    session: *const ChiffSession,
    json: *const c_char,
    rubato: *const ChiffRubato,
    at: i64,
    gain_db: f64,
    pan: f64,
    place: *mut ChiffErrorPlace,
) -> c_int {
    let mut wrong = UNKNOWN;
    let added = guarded_at(&mut wrong, || {
        // SAFETY: null or live and used by this call alone, by the contract.
        let timeline = unsafe { timeline.as_mut() }.ok_or_else(|| null("timeline"))?;
        // SAFETY: null or live, by the contract.
        let session = unsafe { session.as_ref() }.ok_or_else(|| null("session"))?;
        // SAFETY: by the contract.
        let json = unsafe { text(json, "json") }?;
        let track = chiff_json::track(json)?;
        // SAFETY: null or live, by the contract.
        let track = match unsafe { rubato.as_ref() } {
            Some(rubato) => rubato.0.apply(track),
            None => track,
        };
        let part = Part::track(&session.0, &track).map_err(|e| Failure::planning(&e))?;
        let part = part.at(Micros(at)).gain_db(gain_db).pan(pan);
        timeline.0.add(part).map_err(|e| refused(&e))
    });
    if !place.is_null() {
        // SAFETY: not null and writable, by the contract.
        unsafe { place.write(wrong) };
    }
    added.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Adds `audio` to `timeline` from `at` µs on, louder by `gain_db`, at `pan`.
///
/// # Safety
///
/// `timeline` is null or live, and no other call on it runs; `audio` is
/// null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_add_audio(
    timeline: *mut ChiffTimeline,
    audio: *const ChiffAudio,
    at: i64,
    gain_db: f64,
    pan: f64,
) -> c_int {
    let added = guarded(|| {
        // SAFETY: null or live and used by this call alone, by the contract.
        let timeline = unsafe { timeline.as_mut() }.ok_or_else(|| null("timeline"))?;
        // SAFETY: null or live, by the contract.
        let audio = unsafe { audio.as_ref() }.ok_or_else(|| null("audio"))?;
        let part = audio.0.clone().at(Micros(at)).gain_db(gain_db).pan(pan);
        timeline.0.add(part).map_err(|e| refused(&e))
    });
    added.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Makes an empty timeline into `out` that takes sounds from `other`.
///
/// # Safety
///
/// - `other` is null or live, and nothing is being added to it.
/// - `out` is null or points to a `ChiffTimeline *` writable during the
///   call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_sharing(
    other: *const ChiffTimeline,
    out: *mut *mut ChiffTimeline,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        make(out, || {
            let other = other.as_ref().ok_or_else(|| null("other"))?;
            Ok(ChiffTimeline(Timeline::sharing(&other.0)))
        })
    }
}

/// Renders the sound needed soonest from sample `from` on; `rendered` tells
/// whether there was one.
///
/// # Safety
///
/// - `timeline` is null or live, and nothing is being added to it.
/// - `rendered` is null or points to a `bool` writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_render_next(
    timeline: *const ChiffTimeline,
    from: u64,
    rendered: *mut bool,
) -> c_int {
    let next = guarded(|| {
        // SAFETY: null or live, by the contract.
        let timeline = unsafe { timeline.as_ref() }.ok_or_else(|| null("timeline"))?;
        if rendered.is_null() {
            return Err(null("rendered"));
        }
        timeline.0.render_next(from).map_err(|e| refused(&e))
    });
    if !rendered.is_null() {
        // SAFETY: not null and writable, by the contract.
        unsafe { rendered.write(next == Ok(true)) };
    }
    next.map_or_else(|code| code, |_| CHIFF_OK)
}

/// The sample up to which a mixer going to `from` can be read now; 0 for
/// null.
///
/// # Safety
///
/// As `chiff_timeline_samples`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_ready(timeline: *const ChiffTimeline, from: u64) -> u64 {
    // SAFETY: by the contract above.
    unsafe { timeline.as_ref() }.map_or(0, |timeline| timeline.0.ready(from))
}

/// About how loud the loudest 400 ms are, in LUFS, rendered or not; negative
/// infinity for silence and for null.
///
/// # Safety
///
/// `timeline` is null or live, and nothing is being added to it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_estimate(timeline: *const ChiffTimeline) -> f64 {
    // SAFETY: null or live, by the contract.
    let Some(timeline) = (unsafe { timeline.as_ref() }) else {
        return f64::NEG_INFINITY;
    };
    catch_unwind(AssertUnwindSafe(|| timeline.0.estimate())).unwrap_or(f64::NEG_INFINITY)
}

/// Gives the loudness of the loudest 400 ms in LUFS and the peak in dB;
/// false, and neither, for null and before all is rendered.
///
/// # Safety
///
/// - `timeline` is null or live, and nothing is being added to it.
/// - `loudest` and `peak` are each null or point to a `double` writable
///   during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_measure(
    timeline: *const ChiffTimeline,
    loudest: *mut f64,
    peak: *mut f64,
) -> bool {
    // SAFETY: null or live, by the contract.
    let Some(timeline) = (unsafe { timeline.as_ref() }) else {
        return false;
    };
    let measured = catch_unwind(AssertUnwindSafe(|| timeline.0.measure()));
    let Ok(Some(measured)) = measured else {
        return false;
    };
    for (to, value) in [(loudest, measured.loudest), (peak, measured.peak)] {
        if !to.is_null() {
            // SAFETY: not null and writable, by the contract.
            unsafe { to.write(value) };
        }
    }
    true
}

/// Samples from the first to the end of what ends last; 0 for null.
///
/// # Safety
///
/// `timeline` is null or live, and nothing is being added to it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_samples(timeline: *const ChiffTimeline) -> u64 {
    // SAFETY: by the contract above.
    unsafe { timeline.as_ref() }.map_or(0, |timeline| timeline.0.samples())
}

/// Samples from the first to where the last note is let go, or audio ends if that
/// is later; 0 for null.
///
/// # Safety
///
/// As `chiff_timeline_samples`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_held(timeline: *const ChiffTimeline) -> u64 {
    // SAFETY: by the contract above.
    unsafe { timeline.as_ref() }.map_or(0, |timeline| timeline.0.held())
}

/// The sample its time 0 falls on; 0 for null.
///
/// # Safety
///
/// As `chiff_timeline_samples`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_lead_in(timeline: *const ChiffTimeline) -> u64 {
    // SAFETY: by the contract above.
    unsafe { timeline.as_ref() }.map_or(0, |timeline| timeline.0.lead_in())
}

/// The sample that `at` µs falls on; 0 for a time before 0
/// and for null.
///
/// # Safety
///
/// As `chiff_timeline_samples`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_sample_at(timeline: *const ChiffTimeline, at: i64) -> u64 {
    // SAFETY: by the contract above.
    unsafe { timeline.as_ref() }.map_or(0, |timeline| timeline.0.sample_at(Micros(at)))
}

/// Puts the largest absolute sample a mixer of `timeline` gives, from 0 to
/// its end, into `peak`; nothing on failure.
///
/// # Safety
///
/// - `timeline` is null or live, and nothing is being added to it.
/// - `peak` is null or points to a float writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_peak(
    timeline: *const ChiffTimeline,
    peak: *mut f32,
) -> c_int {
    let measured = guarded(|| {
        // SAFETY: null or live, by the contract above.
        let timeline = unsafe { timeline.as_ref() }.ok_or_else(|| null("timeline"))?;
        if peak.is_null() {
            return Err(null("peak"));
        }
        Ok(timeline.0.peak())
    });
    match measured {
        Ok(measured) => {
            // SAFETY: not null and writable, by the contract above.
            unsafe { peak.write(measured) };
            CHIFF_OK
        }
        Err(code) => code,
    }
}

/// Frees a timeline; nothing for null. Its mixers stay.
///
/// # Safety
///
/// `timeline` is null or what `chiff_timeline_new` put into its `out`,
/// not freed since, and no call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_free(timeline: *mut ChiffTimeline) {
    // SAFETY: by the contract above.
    unsafe { free(timeline) };
}
