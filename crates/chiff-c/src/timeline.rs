//! The timeline through C: tracks, plans and finished audio on one time
//! axis, rendered while it plays and read block by block.

use std::ffi::{c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::slice;
use std::sync::Arc;

use chiff::{Micros, Mixer, Part, Timeline};

use crate::plans::{
    ChiffErrorPlace, ChiffPlans, ChiffSession, PlannedClip, UNKNOWN, guarded_at, text,
};
use crate::rubato::ChiffRubato;
use crate::{
    CHIFF_ERROR_INVALID_CLIP, CHIFF_ERROR_INVALID_INDEX, CHIFF_ERROR_INVALID_SAMPLE_RATE,
    CHIFF_ERROR_NULL_ARGUMENT, CHIFF_OK, Failure, fail, guarded,
};

/// Mono samples at their rate, shared by the timelines and mixers they
/// sound in.
pub struct ChiffAudio {
    samples: Arc<[f32]>,
    sample_rate: u32,
    part: Part,
}

impl ChiffAudio {
    fn new(samples: Arc<[f32]>, sample_rate: u32) -> Result<ChiffAudio, Failure> {
        let part = Part::audio(samples.clone(), sample_rate).map_err(|e| refused(&e))?;
        Ok(ChiffAudio {
            samples,
            sample_rate,
            part,
        })
    }
}

/// A piece: `chiff::Timeline`.
pub struct ChiffTimeline(Timeline);

/// A play head on a piece: `chiff::Mixer`.
pub struct ChiffMixer(Mixer);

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
            ChiffAudio::new(samples, sample_rate)
        })
    }
}

/// Renders clip `clip` of track `track` of `plans` into `out`: the samples
/// of `chiff_render_clip`, at the plan's rate.
///
/// # Safety
///
/// - `plans` is null or a live plans handle.
/// - `out` is null or points to a `ChiffAudio *` writable during the
///   call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_render_clip_audio(
    plans: *const ChiffPlans,
    track: usize,
    clip: usize,
    out: *mut *mut ChiffAudio,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        make(out, || {
            let planned = PlannedClip::of(plans, track, clip)?;
            ChiffAudio::new(planned.render()?.into(), planned.sample_rate)
        })
    }
}

/// Frees audio; nothing for null. Timelines and mixers it sounds in keep
/// its samples.
///
/// # Safety
///
/// `audio` is null or what `chiff_audio_new` or `chiff_render_clip_audio`
/// put into its `out`, not freed since, and no call on it runs.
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

/// Adds the track `json` describes, planned under `session` and not
/// rendered yet, to `timeline`, played in `rubato` if not null, its 0 at
/// `at` µs, louder by `gain_db`.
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
        let part =
            Part::track(&session.session, &track).map_err(|e| Failure::planning(&e).in_track(0))?;
        let part = part.at(Micros(at)).gain_db(gain_db);
        timeline.0.add(part).map_err(|e| refused(&e))
    });
    if !place.is_null() {
        // SAFETY: not null and writable, by the contract.
        unsafe { place.write(wrong) };
    }
    added.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Adds track `track` of `plans` to `timeline`, its 0 at `at` µs, louder
/// by `gain_db`; `clips` holds the samples of its `count` clips, in their
/// order.
///
/// # Safety
///
/// - `timeline` is null or live, and no other call on it runs.
/// - `plans` is null or live.
/// - `clips` is null or points to `count` pointers, each null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_add_plan(
    timeline: *mut ChiffTimeline,
    plans: *const ChiffPlans,
    track: usize,
    clips: *const *mut ChiffAudio,
    count: usize,
    at: i64,
    gain_db: f64,
) -> c_int {
    let added = guarded(|| {
        // SAFETY: null or live and used by this call alone, by the contract.
        let timeline = unsafe { timeline.as_mut() }.ok_or_else(|| null("timeline"))?;
        // SAFETY: null or live, by the contract.
        let plans = unsafe { plans.as_ref() }.ok_or_else(|| null("plans"))?;
        let planned = plans.plans.len();
        let plan = plans.plans.get(track).ok_or_else(|| {
            Failure::new(
                CHIFF_ERROR_INVALID_INDEX,
                format!("track {track} of {planned}"),
            )
        })?;
        if count != plan.clips().len() {
            return Err(Failure::new(
                CHIFF_ERROR_INVALID_CLIP,
                format!("{count} clips for a plan of {}", plan.clips().len()),
            ));
        }
        if clips.is_null() && count > 0 {
            return Err(null("clips"));
        }
        // SAFETY: `count` pointers, each null or live, by the contract.
        let clips: Vec<Option<&ChiffAudio>> =
            unsafe { (0..count).map(|i| clips.add(i).read().as_ref()).collect() };
        let rate = plan.sample_rate();
        if let Some(clip) = clips.iter().flatten().find(|c| c.sample_rate != rate) {
            return Err(Failure::new(
                CHIFF_ERROR_INVALID_SAMPLE_RATE,
                format!("a clip at {} Hz for a plan at {rate} Hz", clip.sample_rate),
            ));
        }
        let mut clips = clips.into_iter();
        Part::plan(plan.clone(), |_| {
            clips.next().flatten().map(|clip| clip.samples.clone())
        })
        .and_then(|part| timeline.0.add(part.at(Micros(at)).gain_db(gain_db)))
        .map_err(|e| refused(&e))
    });
    added.map_or_else(|code| code, |()| CHIFF_OK)
}

/// Adds `audio` to `timeline` from `at` µs on, louder by `gain_db`.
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
) -> c_int {
    let added = guarded(|| {
        // SAFETY: null or live and used by this call alone, by the contract.
        let timeline = unsafe { timeline.as_mut() }.ok_or_else(|| null("timeline"))?;
        // SAFETY: null or live, by the contract.
        let audio = unsafe { audio.as_ref() }.ok_or_else(|| null("audio"))?;
        let part = audio.part.clone().at(Micros(at)).gain_db(gain_db);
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

/// Samples from 0 to the end of what ends last; 0 for null.
///
/// # Safety
///
/// `timeline` is null or live, and nothing is being added to it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_timeline_samples(timeline: *const ChiffTimeline) -> u64 {
    // SAFETY: by the contract above.
    unsafe { timeline.as_ref() }.map_or(0, |timeline| timeline.0.samples())
}

/// Samples from 0 to where the last note is let go, or audio ends if that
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

/// The sample that something at `at` µs starts on; 0 for a time before 0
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

/// Makes a mixer at the start of `timeline`, of what it holds now, into
/// `out`.
///
/// # Safety
///
/// - `timeline` is null or live, and nothing is being added to it.
/// - `out` is null or points to a `ChiffMixer *` writable during the
///   call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_new(
    timeline: *const ChiffTimeline,
    out: *mut *mut ChiffMixer,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        make(out, || {
            let timeline = timeline.as_ref().ok_or_else(|| null("timeline"))?;
            Ok(ChiffMixer(timeline.0.mixer()))
        })
    }
}

/// Fills `buf` with the next `len` samples and gives how many were the
/// piece's and rendered, the rest silence; none for a null `mixer`, and nothing is
/// written to a null `buf`. Allocates nothing and leaves the last error as
/// it is.
///
/// # Safety
///
/// `mixer` is null or live, and no other call on it runs; `buf` is null or
/// points to `len` floats writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_fill(
    mixer: *mut ChiffMixer,
    buf: *mut f32,
    len: usize,
) -> usize {
    if buf.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: `len` writable floats, by the contract, which zero bytes
    // initialise.
    let out = unsafe {
        ptr::write_bytes(buf, 0, len);
        slice::from_raw_parts_mut(buf, len)
    };
    // SAFETY: null or live and used by this call alone, by the contract.
    let Some(mixer) = (unsafe { mixer.as_mut() }) else {
        return 0;
    };
    catch_unwind(AssertUnwindSafe(|| mixer.0.fill(out))).unwrap_or(0)
}

/// Goes to sample `sample`; nothing for null. Allocates nothing and leaves
/// the last error as it is.
///
/// # Safety
///
/// `mixer` is null or live, and no other call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_seek(mixer: *mut ChiffMixer, sample: u64) {
    // SAFETY: by the contract above.
    if let Some(mixer) = unsafe { mixer.as_mut() } {
        mixer.0.seek(sample);
    }
}

/// The sample the next fill starts with; 0 for null.
///
/// # Safety
///
/// `mixer` is null or live, and no fill or seek of it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_position(mixer: *const ChiffMixer) -> u64 {
    // SAFETY: by the contract above.
    unsafe { mixer.as_ref() }.map_or(0, |mixer| mixer.0.position())
}

/// The timeline's samples when the mixer was made; 0 for null.
///
/// # Safety
///
/// As `chiff_mixer_position`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_samples(mixer: *const ChiffMixer) -> u64 {
    // SAFETY: by the contract above.
    unsafe { mixer.as_ref() }.map_or(0, |mixer| mixer.0.samples())
}

/// The timeline's sample rate; 0 for null.
///
/// # Safety
///
/// As `chiff_mixer_position`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_sample_rate(mixer: *const ChiffMixer) -> u32 {
    // SAFETY: by the contract above.
    unsafe { mixer.as_ref() }.map_or(0, |mixer| mixer.0.sample_rate())
}

/// Frees a mixer; nothing for null.
///
/// # Safety
///
/// `mixer` is null or what `chiff_mixer_new` put into its `out`, not freed
/// since, and no call on it runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_free(mixer: *mut ChiffMixer) {
    // SAFETY: by the contract above.
    unsafe { free(mixer) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plans::{
        chiff_plan, chiff_plan_all, chiff_plans_free, chiff_render_clip, chiff_session_free,
        chiff_session_new,
    };
    use crate::tests::last_error;
    use crate::{CHIFF_ERROR_INVALID_AUDIO, CHIFF_ERROR_INVALID_GAIN, CHIFF_ERROR_INVALID_START};
    use chiff::{Data, Plan};
    use serde_json::Value;
    use std::ffi::CString;

    const PIECE: &str = include_str!("../fixtures/piece.json");
    const RATE: u32 = 24_000;

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    fn bits(samples: &[f32]) -> Vec<u32> {
        samples.iter().map(|s| s.to_bits()).collect()
    }

    type Clips = Vec<Arc<[f32]>>;

    /// The piece's plans through C and through Rust, and their clips.
    fn piece() -> (*mut ChiffPlans, Vec<Plan>, Vec<Clips>) {
        let piece: Value = serde_json::from_str(PIECE).unwrap();
        let (session, tracks) = (piece["session"].to_string(), piece["tracks"].to_string());
        let (mut handle, mut plans) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: C strings and locals.
        unsafe {
            let code = chiff_session_new(c(&session).as_ptr(), ptr::null(), &mut handle);
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            let code = chiff_plan_all(handle, c(&tracks).as_ptr(), &mut plans, ptr::null_mut());
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            chiff_session_free(handle);
        }
        let session = chiff_json::session(&session, Data::default())
            .unwrap_or_else(|_| panic!("the piece's session"));
        let tracks = chiff_json::tracks(&tracks).unwrap();
        let rust = session.plan_all(&tracks).unwrap();
        let mut renderer = session.renderer();
        let clips = rust
            .iter()
            .map(|plan| {
                plan.clips()
                    .iter()
                    .map(|clip| renderer.render_clip(clip).unwrap().samples.into())
                    .collect()
            })
            .collect();
        (plans, rust, clips)
    }

    fn audio(samples: &[f32], rate: u32) -> *mut ChiffAudio {
        let mut audio = ptr::dangling_mut();
        // SAFETY: a slice and a local.
        let code = unsafe { chiff_audio_new(samples.as_ptr(), samples.len(), rate, &mut audio) };
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        audio
    }

    fn new_timeline(unlimited: bool) -> *mut ChiffTimeline {
        let mut timeline = ptr::dangling_mut();
        // SAFETY: a local.
        let code = unsafe { chiff_timeline_new(RATE, unlimited, &mut timeline) };
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        timeline
    }

    #[test]
    fn mixes_as_the_rust_api_and_frees_in_any_order() {
        let click = [0.9f32, -0.9, 0.5, 0.25];
        for unlimited in [false, true] {
            let (plans, rust, clips) = piece();
            let mut want = Timeline::new(RATE).unwrap();
            if unlimited {
                want = want.unlimited();
            }
            let timeline = new_timeline(unlimited);
            for (t, (plan, clips)) in rust.into_iter().zip(&clips).enumerate() {
                let (at, gain) = (t as i64 * 100_001, 9.0 - t as f64);
                let handles: Vec<_> = clips.iter().map(|clip| audio(clip, RATE)).collect();
                // SAFETY: live handles; the clips are freed once added.
                unsafe {
                    let code = chiff_timeline_add_plan(
                        timeline,
                        plans,
                        t,
                        handles.as_ptr(),
                        handles.len(),
                        at,
                        gain,
                    );
                    assert_eq!(code, CHIFF_OK, "{}", last_error());
                    handles.into_iter().for_each(|h| chiff_audio_free(h));
                }
                let mut clips = clips.iter().cloned();
                let part = Part::plan(plan, |_| clips.next()).unwrap();
                want.add(part.at(Micros(at)).gain_db(gain)).unwrap();
            }
            let sound = audio(&click, RATE);
            for at in [0, 700_000] {
                // SAFETY: live handles.
                let code = unsafe { chiff_timeline_add_audio(timeline, sound, at, -1.5) };
                assert_eq!(code, CHIFF_OK, "{}", last_error());
                let part = Part::audio(click, RATE).unwrap();
                want.add(part.at(Micros(at)).gain_db(-1.5)).unwrap();
            }
            let mut mixer = ptr::null_mut();
            let mut peak = f32::NAN;
            // SAFETY: live handles, each freed once, before the mixer is read.
            unsafe {
                assert_eq!(chiff_timeline_peak(timeline, &mut peak), CHIFF_OK);
                assert_eq!(chiff_mixer_new(timeline, &mut mixer), CHIFF_OK);
                assert_eq!(chiff_timeline_samples(timeline), want.samples());
                assert_eq!(chiff_timeline_sample_at(timeline, 700_000), 16_800);
                assert_eq!(chiff_timeline_sample_at(timeline, -1), 0);
                chiff_audio_free(sound);
                chiff_timeline_free(timeline);
                chiff_plans_free(plans);
            }
            let samples = want.samples() as usize;
            let mut whole = vec![0.0; samples + 10];
            assert_eq!(want.mixer().fill(&mut whole), samples);
            let loud = whole.iter().any(|s| s.abs() > 0.89);
            assert_eq!(loud, unlimited);
            assert_eq!(peak, whole.iter().fold(0.0, |p, s| s.abs().max(p)));

            let mut got = vec![f32::NAN; whole.len()];
            // SAFETY: a live mixer, buffers of their lengths.
            unsafe {
                assert_eq!(chiff_mixer_samples(mixer), samples as u64);
                assert_eq!(chiff_mixer_sample_rate(mixer), RATE);
                let mut count = 0;
                for block in got.chunks_mut(511) {
                    count += chiff_mixer_fill(mixer, block.as_mut_ptr(), block.len());
                }
                assert_eq!(count, samples);
                assert_eq!(bits(&got), bits(&whole));
                assert_eq!(chiff_mixer_position(mixer), samples as u64);
                chiff_mixer_seek(mixer, 16_000);
                assert_eq!(chiff_mixer_fill(mixer, got.as_mut_ptr(), 1000), 1000);
                assert_eq!(bits(&got[..1000]), bits(&whole[16_000..17_000]));
                chiff_mixer_free(mixer);
            }
        }
    }

    /// Both timelines are read once the plans are freed.
    #[test]
    fn renders_clips_to_audio_as_into_buffers() {
        let (plans, rust, _) = piece();
        let timelines = [new_timeline(true), new_timeline(true)];
        for (t, plan) in rust.iter().enumerate() {
            let mut handles = [Vec::new(), Vec::new()];
            for (i, clip) in plan.clips().iter().enumerate() {
                let mut buf = vec![f32::NAN; clip.samples()];
                let mut rendered = ptr::dangling_mut();
                // SAFETY: live plans, a buffer of its length, a local.
                unsafe {
                    let code = chiff_render_clip(plans, t, i, buf.as_mut_ptr(), buf.len());
                    assert_eq!(code, CHIFF_OK, "{}", last_error());
                    let code = chiff_render_clip_audio(plans, t, i, &mut rendered);
                    assert_eq!(code, CHIFF_OK, "{}", last_error());
                    assert_eq!((*rendered).sample_rate, RATE);
                    assert_eq!(bits(&(*rendered).samples), bits(&buf), "track {t} clip {i}");
                }
                handles[0].push(audio(&buf, RATE));
                handles[1].push(rendered);
            }
            for (timeline, handles) in timelines.into_iter().zip(handles) {
                let (clips, count) = (handles.as_ptr(), handles.len());
                // SAFETY: live handles; the clips are freed once added.
                unsafe {
                    let code = chiff_timeline_add_plan(timeline, plans, t, clips, count, 0, 0.0);
                    assert_eq!(code, CHIFF_OK, "{}", last_error());
                    handles.into_iter().for_each(|h| chiff_audio_free(h));
                }
            }
        }
        let mut sound = ptr::null_mut();
        // SAFETY: live handles, each freed once, the audio used after its
        // plans.
        unsafe {
            assert_eq!(chiff_render_clip_audio(plans, 0, 0, &mut sound), CHIFF_OK);
            chiff_plans_free(plans);
            for timeline in timelines {
                let code = chiff_timeline_add_audio(timeline, sound, 500_000, -3.0);
                assert_eq!(code, CHIFF_OK, "{}", last_error());
            }
            chiff_audio_free(sound);
        }
        let [want, got] = timelines.map(|timeline| {
            let mut mixer = ptr::null_mut();
            // SAFETY: live handles, each freed once, a buffer of its length.
            unsafe {
                assert_eq!(chiff_mixer_new(timeline, &mut mixer), CHIFF_OK);
                chiff_timeline_free(timeline);
                let mut out = vec![f32::NAN; chiff_mixer_samples(mixer) as usize];
                let count = chiff_mixer_fill(mixer, out.as_mut_ptr(), out.len());
                assert_eq!(count, out.len());
                chiff_mixer_free(mixer);
                out
            }
        });
        assert!(want.iter().any(|s| *s != 0.0));
        assert_eq!(bits(&got), bits(&want));
    }

    #[test]
    fn refuses_a_clip_to_audio_past_the_plans() {
        let (plans, rust, _) = piece();
        let count = rust[1].clips().len();
        let past = format!("clip {count} of {count} in track 1");
        let tracks = format!("track 99 of {}", rust.len());
        for (from, track, clip, code, message) in [
            (
                ptr::null_mut(),
                0,
                0,
                CHIFF_ERROR_NULL_ARGUMENT,
                "plans is NULL",
            ),
            (plans, 99, 0, CHIFF_ERROR_INVALID_INDEX, &tracks),
            (plans, 1, count, CHIFF_ERROR_INVALID_INDEX, &past),
        ] {
            let mut out = ptr::dangling_mut();
            // SAFETY: null or live plans, a local.
            let got = unsafe { chiff_render_clip_audio(from, track, clip, &mut out) };
            assert_eq!((got, last_error().as_str()), (code, message));
            assert!(out.is_null());
        }
        // SAFETY: live plans, a null out; the plans freed once.
        unsafe {
            assert_eq!(
                chiff_render_clip_audio(plans, 0, 0, ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "out is NULL");
            chiff_plans_free(plans);
        }
    }

    /// The piece's tracks added as they are, rendered in between.
    #[test]
    fn renders_tracks_as_the_rust_api() {
        let piece: Value = serde_json::from_str(PIECE).unwrap();
        let tracks: Vec<CString> = piece["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|track| c(&track.to_string()))
            .collect();
        let (plans, rust, clips) = self::piece();
        let mut want = Timeline::new(RATE).unwrap();
        let timeline = new_timeline(false);
        let mut session = ptr::null_mut();
        // SAFETY: C strings, live handles and locals; each handle freed once.
        unsafe {
            chiff_plans_free(plans);
            let json = c(&piece["session"].to_string());
            let code = chiff_session_new(json.as_ptr(), ptr::null(), &mut session);
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            for (t, ((plan, clips), track)) in rust.into_iter().zip(clips).zip(&tracks).enumerate()
            {
                let (at, gain) = (t as i64 * 100_001, -(t as f64));
                let mut place = ChiffErrorPlace { track: 3, event: 3 };
                let code = chiff_timeline_add_track(
                    timeline,
                    session,
                    track.as_ptr(),
                    ptr::null(),
                    at,
                    gain,
                    &mut place,
                );
                assert_eq!((code, place), (CHIFF_OK, UNKNOWN), "{}", last_error());
                let mut clips = clips.into_iter();
                let part = Part::plan(plan, |_| clips.next()).unwrap();
                want.add(part.at(Micros(at)).gain_db(gain)).unwrap();
            }
            chiff_session_free(session);
            let samples = want.samples();
            let mut whole = vec![0.0; samples as usize];
            want.mixer().fill(&mut whole);

            let (mut loudest, mut peak) = (1.0, 1.0);
            let mut mixer = ptr::null_mut();
            assert_eq!(chiff_mixer_new(timeline, &mut mixer), CHIFF_OK);
            assert_eq!(chiff_timeline_ready(timeline, 0), 0);
            assert!(!chiff_timeline_measure(timeline, &mut loudest, &mut peak));
            assert_eq!((loudest, peak), (1.0, 1.0));
            assert_eq!(chiff_timeline_estimate(timeline), want.estimate());
            assert_eq!(chiff_timeline_held(timeline), want.held());
            assert!((1..samples).contains(&want.held()));
            assert_eq!(chiff_timeline_estimate(ptr::null()), f64::NEG_INFINITY);

            let mut got = vec![0.0; whole.len()];
            let mut at = 0;
            let mut rendered = true;
            while rendered {
                assert_eq!(
                    chiff_timeline_render_next(timeline, at as u64, &mut rendered),
                    CHIFF_OK
                );
                at += chiff_mixer_fill(mixer, got[at..].as_mut_ptr(), got.len() - at);
                assert_eq!(chiff_timeline_ready(timeline, 0), at as u64);
            }
            assert_eq!(at as u64, samples);
            assert_eq!(bits(&got), bits(&whole));
            assert!(chiff_timeline_measure(timeline, &mut loudest, &mut peak));
            let measured = want.measure().unwrap();
            assert_eq!((loudest, peak), (measured.loudest, measured.peak));

            let mut again = ptr::null_mut();
            assert_eq!(chiff_timeline_sharing(timeline, &mut again), CHIFF_OK);
            assert_eq!(chiff_timeline_samples(again), 0);
            for handle in [timeline, again] {
                chiff_timeline_free(handle);
            }
            chiff_mixer_free(mixer);
        }
    }

    #[test]
    fn refuses_tracks_it_cannot_plan() {
        let timeline = new_timeline(false);
        let mut session = ptr::null_mut();
        let track = |event: &str| {
            c(&format!(
                "{{\"instrument\": {{\"harp\": {{}}}}, \"style\": \"strums\", \"events\": [{event}]}}"
            ))
        };
        let good =
            track("{\"note\": {\"pitch\": {\"key\": 60}, \"start\": 0, \"length\": 500000}}");
        // SAFETY: C strings, live handles, nulls and locals.
        unsafe {
            let json = c("{\"sample_rate\": 24000}");
            let code = chiff_session_new(json.as_ptr(), ptr::null(), &mut session);
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            let add = |track: &CString, at| {
                let mut place = ChiffErrorPlace { track: 3, event: 3 };
                let code = chiff_timeline_add_track(
                    timeline,
                    session,
                    track.as_ptr(),
                    ptr::null(),
                    at,
                    0.0,
                    &mut place,
                );
                (code, place)
            };
            let early =
                track("{\"note\": {\"pitch\": {\"key\": 60}, \"start\": -1, \"length\": 500000}}");
            assert_eq!(
                add(&early, 0),
                (
                    CHIFF_ERROR_INVALID_START,
                    ChiffErrorPlace { track: 0, event: 0 }
                )
            );
            assert_eq!(
                add(&c("{"), 0),
                (crate::CHIFF_ERROR_BAD_JSON, UNKNOWN),
                "{}",
                last_error()
            );
            assert_eq!(add(&good, -1), (CHIFF_ERROR_INVALID_START, UNKNOWN));
            assert_eq!(chiff_timeline_samples(timeline), 0);
            assert_eq!(
                chiff_timeline_add_track(
                    timeline,
                    ptr::null(),
                    good.as_ptr(),
                    ptr::null(),
                    0,
                    0.0,
                    ptr::null_mut()
                ),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "session is NULL");
            let mut rendered = true;
            assert_eq!(
                chiff_timeline_render_next(ptr::null(), 0, &mut rendered),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert!(!rendered);
            assert_eq!(
                chiff_timeline_render_next(timeline, 0, ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(chiff_timeline_ready(ptr::null(), 5), 0);
            let mut out = ptr::dangling_mut();
            assert_eq!(
                chiff_timeline_sharing(ptr::null(), &mut out),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert!(out.is_null());
            assert!(!chiff_timeline_measure(
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut()
            ));
            chiff_session_free(session);
            chiff_timeline_free(timeline);
        }
    }

    #[test]
    fn refuses_what_does_not_fit() {
        let (plans, _, clips) = piece();
        let timeline = new_timeline(false);
        let handles: Vec<_> = clips[0].iter().map(|clip| audio(clip, RATE)).collect();
        let good = handles.clone();
        assert!(good.len() > 1);
        let short = audio(&[0.0; 5], RATE);
        let other = audio(&[0.0; 5], 48_000);
        let with = |first: *mut ChiffAudio| {
            let mut clips = good.clone();
            clips[0] = first;
            clips
        };
        let add = |track, clips: &[*mut ChiffAudio], at, gain| {
            // SAFETY: live handles.
            let code = unsafe {
                chiff_timeline_add_plan(
                    timeline,
                    plans,
                    track,
                    clips.as_ptr(),
                    clips.len(),
                    at,
                    gain,
                )
            };
            (code, last_error())
        };
        for (got, code, message) in [
            (
                add(99, &good, 0, 0.0),
                CHIFF_ERROR_INVALID_INDEX,
                "track 99 of",
            ),
            (
                add(0, &good[1..], 0, 0.0),
                CHIFF_ERROR_INVALID_CLIP,
                "clips for a plan of",
            ),
            (
                add(0, &with(short), 0, 0.0),
                CHIFF_ERROR_INVALID_CLIP,
                "too few samples for clip 0: 5",
            ),
            (
                add(0, &with(ptr::null_mut()), 0, 0.0),
                CHIFF_ERROR_INVALID_CLIP,
                "too few samples for clip 0: 0",
            ),
            (
                add(0, &with(other), 0, 0.0),
                CHIFF_ERROR_INVALID_SAMPLE_RATE,
                "a clip at 48000 Hz for a plan at 24000 Hz",
            ),
            (add(0, &good, -1, 0.0), CHIFF_ERROR_INVALID_START, "-1"),
            (add(0, &good, 0, f64::NAN), CHIFF_ERROR_INVALID_GAIN, "NaN"),
        ] {
            assert_eq!(got.0, code, "{message}");
            assert!(got.1.contains(message), "{} / {message}", got.1);
        }
        // SAFETY: live handles, nulls and locals; each handle freed once.
        unsafe {
            assert_eq!(chiff_timeline_samples(timeline), 0);
            assert_eq!(
                chiff_timeline_add_audio(timeline, other, 0, 0.0),
                CHIFF_ERROR_INVALID_SAMPLE_RATE
            );
            assert_eq!(
                chiff_timeline_add_audio(timeline, ptr::null(), 0, 0.0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(
                chiff_timeline_add_audio(ptr::null_mut(), short, 0, 0.0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "timeline is NULL");
            let count = good.len();
            assert_eq!(
                chiff_timeline_add_plan(timeline, plans, 0, ptr::null(), count, 0, 0.0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(
                chiff_timeline_add_plan(timeline, ptr::null(), 0, ptr::null(), 0, 0, 0.0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            for handle in handles.into_iter().chain([short, other]) {
                chiff_audio_free(handle);
            }
            chiff_plans_free(plans);
            chiff_timeline_free(timeline);

            let mut audio = ptr::dangling_mut();
            let samples = [0.0, f32::NAN];
            assert_eq!(
                chiff_audio_new(samples.as_ptr(), 2, RATE, &mut audio),
                CHIFF_ERROR_INVALID_AUDIO
            );
            assert!(audio.is_null());
            assert_eq!(
                chiff_audio_new(ptr::null(), 2, RATE, &mut audio),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(
                chiff_audio_new(samples.as_ptr(), 1, RATE, ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(chiff_audio_new(ptr::null(), 0, RATE, &mut audio), CHIFF_OK);
            chiff_audio_free(audio);

            let mut timeline = ptr::dangling_mut();
            assert_eq!(
                chiff_timeline_new(4_000, false, &mut timeline),
                CHIFF_ERROR_INVALID_SAMPLE_RATE
            );
            assert!(timeline.is_null());
            assert_eq!(
                chiff_timeline_new(RATE, false, ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
        }
    }

    #[test]
    fn measures_a_peak_or_says_what_is_null() {
        let timeline = new_timeline(true);
        let sound = audio(&[0.5, -0.75], RATE);
        let mut peak = f32::NAN;
        // SAFETY: live handles, nulls and locals; each handle freed once.
        unsafe {
            assert_eq!(chiff_timeline_peak(timeline, &mut peak), CHIFF_OK);
            assert_eq!(peak, 0.0);
            for _ in 0..2 {
                assert_eq!(chiff_timeline_add_audio(timeline, sound, 0, 0.0), CHIFF_OK);
            }
            assert_eq!(chiff_timeline_peak(timeline, &mut peak), CHIFF_OK);
            assert_eq!((peak, last_error().as_str()), (1.5, ""));
            assert_eq!(
                chiff_timeline_peak(ptr::null(), &mut peak),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!((peak, last_error().as_str()), (1.5, "timeline is NULL"));
            assert_eq!(
                chiff_timeline_peak(timeline, ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "peak is NULL");
            chiff_audio_free(sound);
            chiff_timeline_free(timeline);
        }
    }

    #[test]
    fn adds_a_plan_of_no_clips_from_null() {
        let track = c("{\"instrument\": {\"harp\": {}}, \"style\": \"melody\", \"events\": []}");
        let timeline = new_timeline(false);
        let (mut session, mut plans) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: C strings, live handles and locals; each handle freed once.
        unsafe {
            let json = c("{\"sample_rate\": 24000}");
            let code = chiff_session_new(json.as_ptr(), ptr::null(), &mut session);
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            let code = chiff_plan(session, track.as_ptr(), &mut plans, ptr::null_mut());
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            let code = chiff_timeline_add_plan(timeline, plans, 0, ptr::null(), 0, 0, 0.0);
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            assert_eq!(chiff_timeline_samples(timeline), 0);
            chiff_plans_free(plans);
            chiff_session_free(session);
            chiff_timeline_free(timeline);
        }
    }

    #[test]
    fn takes_null_and_leaves_the_last_error_while_mixing() {
        let timeline = new_timeline(false);
        let sound = audio(&[0.5; 3], RATE);
        let mut mixer = ptr::null_mut();
        let mut buf = [f32::NAN; 4];
        // SAFETY: live handles, nulls and locals; each handle freed once.
        unsafe {
            assert_eq!(chiff_timeline_add_audio(timeline, sound, 0, 0.0), CHIFF_OK);
            assert_eq!(chiff_mixer_new(timeline, &mut mixer), CHIFF_OK);
            assert_eq!(
                chiff_mixer_new(ptr::null(), &mut ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(chiff_mixer_fill(mixer, buf.as_mut_ptr(), 4), 3);
            assert_eq!(buf, [0.5, 0.5, 0.5, 0.0]);
            chiff_mixer_seek(mixer, 0);
            assert_eq!(chiff_mixer_fill(mixer, ptr::null_mut(), 4), 0);
            assert_eq!(chiff_mixer_position(mixer), 0);
            assert_eq!(chiff_mixer_fill(ptr::null_mut(), buf.as_mut_ptr(), 4), 0);
            assert_eq!(buf, [0.0; 4]);
            chiff_mixer_seek(ptr::null_mut(), 3);
            assert_eq!(chiff_mixer_position(ptr::null()), 0);
            assert_eq!(chiff_mixer_samples(ptr::null()), 0);
            assert_eq!(chiff_mixer_sample_rate(ptr::null()), 0);
            assert_eq!(chiff_timeline_samples(ptr::null()), 0);
            assert_eq!(chiff_timeline_held(ptr::null()), 0);
            assert_eq!(chiff_timeline_sample_at(ptr::null(), 5), 0);
            assert_eq!(last_error(), "timeline is NULL");
            chiff_audio_free(sound);
            chiff_audio_free(ptr::null_mut());
            chiff_timeline_free(timeline);
            chiff_timeline_free(ptr::null_mut());
            chiff_mixer_free(mixer);
            chiff_mixer_free(ptr::null_mut());
        }
    }
}
