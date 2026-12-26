//! The timeline through C: tracks and finished audio on one time axis, rendered while it plays and read block by block.

use std::ffi::{c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::slice;
use std::sync::Arc;

use chiff::{Micros, Mixer, Part, Stereo, Timeline};

use crate::rubato::ChiffRubato;
use crate::session::{ChiffErrorPlace, ChiffSession, UNKNOWN, guarded_at, text};
use crate::{CHIFF_ERROR_NULL_ARGUMENT, CHIFF_OK, Failure, fail, guarded};

/// Mono samples at their rate, shared by the timelines and mixers they
/// sound in.
pub struct ChiffAudio(Part);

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

/// 1, or 2 for a timeline in stereo; 0 for null.
///
/// # Safety
///
/// As `chiff_mixer_position`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_mixer_channels(mixer: *const ChiffMixer) -> u32 {
    // SAFETY: by the contract above.
    unsafe { mixer.as_ref() }.map_or(0, |mixer| mixer.0.channels() as u32)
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
    use crate::ChiffData;
    use crate::session::{chiff_session_free, chiff_session_new};
    use crate::tests::last_error;
    use crate::*;
    use chiff::{Data, Session, Track};
    use serde_json::Value;
    use std::ffi::CString;

    const PIECE: &str = include_str!("../fixtures/piece.json");
    const MIXED: &str = include_str!("../fixtures/piece.txt");
    const RATE: u32 = 24_000;

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    fn bits(samples: &[f32]) -> Vec<u32> {
        samples.iter().map(|s| s.to_bits()).collect()
    }

    /// The piece's session and tracks, as JSON each.
    fn piece() -> (String, Vec<String>) {
        let piece: Value = serde_json::from_str(PIECE).unwrap();
        let tracks = piece["tracks"].as_array().unwrap().iter();
        (
            piece["session"].to_string(),
            tracks.map(Value::to_string).collect(),
        )
    }

    /// The same for the Rust API.
    fn rust_piece() -> (Session, Vec<Track>) {
        let (session, tracks) = piece();
        let tracks = tracks.iter().map(|json| chiff_json::track(json).unwrap());
        (
            chiff_json::session(&session, Data::default()).unwrap(),
            tracks.collect(),
        )
    }

    fn new_session(json: &str, data: *const ChiffData) -> *mut ChiffSession {
        let mut session = ptr::dangling_mut();
        // SAFETY: a C string, null or the organ's data, a local.
        let code = unsafe { chiff_session_new(c(json).as_ptr(), data, &mut session) };
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        session
    }

    /// `track` added at `at` µs, louder by `gain_db`.
    fn add_track(
        timeline: *mut ChiffTimeline,
        session: *const ChiffSession,
        track: &str,
        at: i64,
        gain_db: f64,
    ) -> (c_int, ChiffErrorPlace) {
        let (json, rubato) = (c(track), ptr::null());
        let mut place = ChiffErrorPlace { track: 7, event: 7 };
        // SAFETY: live handles or null, a C string, a local.
        let code = unsafe {
            let json = json.as_ptr();
            chiff_timeline_add_track(
                timeline, session, json, rubato, at, gain_db, 0.0, &mut place,
            )
        };
        (code, place)
    }

    fn render(timeline: *const ChiffTimeline) {
        let mut rendered = true;
        while rendered {
            // SAFETY: a live timeline, a local.
            let code = unsafe { chiff_timeline_render_next(timeline, 0, &mut rendered) };
            assert_eq!(code, CHIFF_OK, "{}", last_error());
        }
    }

    /// The samples of `timeline`, rendered.
    fn whole(timeline: &Timeline) -> Vec<f32> {
        while timeline.render_next(0).unwrap() {}
        let mut out = vec![0.0; timeline.samples() as usize];
        assert_eq!(timeline.mixer().fill(&mut out), out.len());
        out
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
            let (session, tracks) = piece();
            let session = new_session(&session, ptr::null());
            let (rust, parts) = rust_piece();
            let mut want = Timeline::new(RATE).unwrap();
            if unlimited {
                want = want.unlimited();
            }
            let timeline = new_timeline(unlimited);
            for (t, (track, part)) in tracks.iter().zip(&parts).enumerate() {
                let (at, gain) = (t as i64 * 100_001, 9.0 - t as f64);
                let added = add_track(timeline, session, track, at, gain);
                assert_eq!(added, (CHIFF_OK, UNKNOWN), "{}", last_error());
                let part = Part::track(&rust, part).unwrap();
                want.add(part.at(Micros(at)).gain_db(gain)).unwrap();
            }
            let sound = audio(&click, RATE);
            for at in [0, 700_000] {
                // SAFETY: live handles.
                let code = unsafe { chiff_timeline_add_audio(timeline, sound, at, -1.5, 0.0) };
                assert_eq!(code, CHIFF_OK, "{}", last_error());
                let part = Part::audio(click, RATE).unwrap();
                want.add(part.at(Micros(at)).gain_db(-1.5)).unwrap();
            }
            render(timeline);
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
                chiff_session_free(session);
            }
            let samples = want.samples() as usize;
            let mut whole = whole(&want);
            whole.resize(samples + 10, 0.0);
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

    /// FNV-1a 64 of the samples' bits, little-endian.
    fn fnv(samples: &[f32]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }

    /// The piece's tracks as the Rust API plays them, which
    /// `fixtures/piece.txt` holds for the Dart test
    /// (`dart/test/timeline_test.dart`): the samples listed within 2^-20. After a change of
    /// sound that is meant, `CHIFF_WRITE_FIXTURES=1` writes the file anew.
    #[test]
    fn mixes_the_piece_as_its_fixture() {
        let (session, tracks) = rust_piece();
        let mut text = String::from(
            "# The tracks of piece.json, each played alone by chiff's Rust API on an\n\
             # unlimited timeline; written by the chiff-c test\n\
             # mixes_the_piece_as_its_fixture on Linux x64.\n\
             # track index count fnv-hash first-16 middle-from middle-16 last-16\n\
             # (f32 bits)\n",
        );
        for (t, track) in tracks.iter().enumerate() {
            let mut timeline = Timeline::new(RATE).unwrap().unlimited();
            timeline.add(Part::track(&session, track).unwrap()).unwrap();
            let out = whole(&timeline);
            let hex = |s: &[f32]| {
                s.iter()
                    .map(|x| format!(" {:08x}", x.to_bits()))
                    .collect::<String>()
            };
            let middle = out.len() / 2;
            text += &format!(
                "track {t} {} {:016x}{} {middle}{}{}\n",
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
            assert_eq!(got[..3], want[..3]);
            for (g, w) in got.iter().zip(want).skip(4) {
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
        let session = new_session(r#"{"sample_rate": 24000}"#, ptr::null());
        let timeline = new_timeline(false);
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
            ("[".to_owned(), CHIFF_ERROR_BAD_JSON, "EOF", (none, none)),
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
                (0, 1),
            ),
            (
                note("").replace("200000", "-1"),
                CHIFF_ERROR_INVALID_START,
                "start -1",
                (0, 1),
            ),
            (
                note(r#", "gain_db": 49"#),
                CHIFF_ERROR_INVALID_GAIN,
                "invalid gain 49",
                (0, 1),
            ),
            (
                note("").replace(r#""melody","#, r#""melody", "gain_db": 49,"#),
                CHIFF_ERROR_INVALID_GAIN,
                "invalid gain 49",
                (0, none),
            ),
            (
                note(r#", "emphasis": 2"#),
                crate::CHIFF_ERROR_INVALID_EMPHASIS,
                "emphasis",
                (0, 1),
            ),
            (
                note(r#", "weight": 2"#),
                CHIFF_ERROR_INVALID_WEIGHT,
                "weight 2",
                (0, 1),
            ),
            (
                note("").replace("200000, \"length\": 100000", "200000, \"length\": 0"),
                CHIFF_ERROR_INVALID_LENGTH,
                "invalid length 0",
                (0, 1),
            ),
            (
                note(r#", "phone": {"vowel": {"formants": {"f1": 900, "f2": 400}}}"#).replace(
                    r#"{"flute": {}}"#,
                    r#"{"voice": {"singer": {"base": "female", "persona": 3}}}"#,
                ),
                crate::CHIFF_ERROR_INVALID_VOWEL,
                "vowel",
                (0, 1),
            ),
            (
                note(r#", "phone": "hum""#),
                CHIFF_ERROR_UNSUPPORTED,
                "not supported",
                (0, none),
            ),
            (
                with(r#"{"chord": {"pitches": [{"key": 62}], "start": 200000, "length": 100000}}"#),
                CHIFF_ERROR_INVALID_EVENT,
                "event at 1",
                (0, 1),
            ),
            (
                note("").replace(
                    r#""melody","#,
                    r#"{"harmony": {"lead": "none"}}, "tempo_factor": 0,"#,
                ),
                CHIFF_ERROR_INVALID_TEMPO_FACTOR,
                "invalid tempo factor 0",
                (0, none),
            ),
            (
                with(
                    r#"{"chord": {"pitches": [{"key": 62}], "start": 200000, "length": 100000,
                    "accent": {"index": 0, "boost_db": 1}}}"#,
                )
                .replace(r#""melody""#, r#"{"harmony": {"lead": "highest"}}"#),
                CHIFF_ERROR_UNSUPPORTED,
                "not supported",
                (0, none),
            ),
        ];
        for (track, code, message, place) in cases {
            let (got, at) = add_track(timeline, session, &track, 0, 0.0);
            assert_eq!(got, code, "{track}: {}", last_error());
            assert!(last_error().contains(message), "{track}: {}", last_error());
            assert_eq!((at.track, at.event), place, "{track}");
        }
        let high = new_session(r#"{"sample_rate": 24000, "a4_hz": 1000}"#, ptr::null());
        let (got, at) = add_track(timeline, high, &note(""), 0, 0.0);
        let first = ChiffErrorPlace {
            track: 0,
            ..UNKNOWN
        };
        assert_eq!((got, at), (CHIFF_ERROR_INVALID_A4, first));
        // SAFETY: live handles, each freed once.
        unsafe {
            assert_eq!(chiff_timeline_samples(timeline), 0);
            chiff_timeline_free(timeline);
            chiff_session_free(session);
            chiff_session_free(high);
        }
    }

    #[cfg(feature = "organ")]
    #[test]
    fn keeps_the_organ_data_of_the_session() {
        let session = new_session(r#"{"sample_rate": 24000}"#, crate::chiff_organ_data());
        let timeline = new_timeline(false);
        let track = r#"{"instrument": {"organ": {}}, "style": "single", "events": [
            {"note": {"pitch": {"key": 60}, "start": 0, "length": 30000}}]}"#;
        let (code, _) = add_track(timeline, session, track, 0, 0.0);
        assert_eq!(code, CHIFF_OK, "{}", last_error());
        // SAFETY: live handles, each freed once, the session before the
        // track is rendered.
        unsafe {
            chiff_session_free(session);
            render(timeline);
            let samples = chiff_timeline_samples(timeline);
            assert!(samples > 720);
            assert_eq!(chiff_timeline_ready(timeline, 0), samples);
            chiff_timeline_free(timeline);
        }
    }

    /// The piece's tracks added as they are, rendered in between.
    #[test]
    fn renders_tracks_as_the_rust_api() {
        let (session, tracks) = piece();
        let session = new_session(&session, ptr::null());
        let (rust, parts) = rust_piece();
        let mut want = Timeline::new(RATE).unwrap();
        let timeline = new_timeline(false);
        for (t, (track, part)) in tracks.iter().zip(&parts).enumerate() {
            let (at, gain) = (t as i64 * 100_001, -(t as f64));
            let added = add_track(timeline, session, track, at, gain);
            assert_eq!(added, (CHIFF_OK, UNKNOWN), "{}", last_error());
            let part = Part::track(&rust, part).unwrap();
            want.add(part.at(Micros(at)).gain_db(gain)).unwrap();
        }
        let whole = whole(&want);
        // SAFETY: live handles and locals; each handle freed once.
        unsafe {
            chiff_session_free(session);
            let samples = want.samples();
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
        let timeline = new_timeline(false);
        let short = audio(&[0.0; 5], RATE);
        let other = audio(&[0.0; 5], 48_000);
        for (at, gain, code, message) in [
            (-1, 0.0, CHIFF_ERROR_INVALID_START, "-1"),
            (0, f64::NAN, CHIFF_ERROR_INVALID_GAIN, "NaN"),
        ] {
            // SAFETY: live handles.
            let got = unsafe { chiff_timeline_add_audio(timeline, short, at, gain, 0.0) };
            assert_eq!(got, code, "{message}");
            assert!(last_error().contains(message), "{}", last_error());
        }
        // SAFETY: live handles, nulls and locals; each handle freed once.
        unsafe {
            assert_eq!(chiff_timeline_samples(timeline), 0);
            assert_eq!(
                chiff_timeline_add_audio(timeline, other, 0, 0.0, 0.0),
                CHIFF_ERROR_INVALID_SAMPLE_RATE
            );
            assert_eq!(
                chiff_timeline_add_audio(timeline, ptr::null(), 0, 0.0, 0.0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(
                chiff_timeline_add_audio(ptr::null_mut(), short, 0, 0.0, 0.0),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            assert_eq!(last_error(), "timeline is NULL");
            chiff_audio_free(short);
            chiff_audio_free(other);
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
                assert_eq!(
                    chiff_timeline_add_audio(timeline, sound, 0, 0.0, 0.0),
                    CHIFF_OK
                );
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
    fn adds_a_track_of_no_events() {
        let session = new_session("{\"sample_rate\": 24000}", ptr::null());
        let timeline = new_timeline(false);
        let track = "{\"instrument\": {\"harp\": {}}, \"style\": \"melody\", \"events\": []}";
        let added = add_track(timeline, session, track, 0, 0.0);
        assert_eq!(added, (CHIFF_OK, UNKNOWN), "{}", last_error());
        // SAFETY: live handles, each freed once.
        unsafe {
            assert_eq!(chiff_timeline_samples(timeline), 0);
            assert_eq!(chiff_timeline_estimate(timeline), f64::NEG_INFINITY);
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
            assert_eq!(
                chiff_timeline_add_audio(timeline, sound, 0, 0.0, 0.0),
                CHIFF_OK
            );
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

    #[test]
    fn mixes_in_stereo_as_the_rust_api() {
        let (json, tracks) = piece();
        let session = new_session(&json, ptr::null());
        let (rust, parts) = rust_piece();
        let mut want = Timeline::new(RATE)
            .unwrap()
            .stereo(Stereo::default())
            .unwrap();
        let timeline = new_timeline(false);
        let Stereo {
            level_db, delay, ..
        } = Stereo::default();
        // The numbers the header names.
        assert_eq!((level_db, delay.0), (8.0, 400));
        let mut place = UNKNOWN;
        let sound = audio(&[0.9; 40], RATE);
        let mut mixer = ptr::null_mut();
        // SAFETY: C strings, live handles, nulls and locals; each handle
        // freed once.
        unsafe {
            for (wrong_db, wrong_delay) in [(-1.0, 400), (8.0, 10_001)] {
                assert_eq!(
                    chiff_timeline_stereo(timeline, wrong_db, wrong_delay),
                    crate::CHIFF_ERROR_INVALID_STEREO
                );
            }
            assert_eq!(
                chiff_timeline_stereo(ptr::null_mut(), 8.0, 400),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            for (t, (track, part)) in tracks.iter().zip(&parts).enumerate() {
                let pan = [-1.0, 0.5, 0.0, 1.0][t % 4];
                let json = c(track);
                let add = |pan, place: &mut ChiffErrorPlace| {
                    let (json, rubato) = (json.as_ptr(), ptr::null());
                    chiff_timeline_add_track(timeline, session, json, rubato, 0, 3.0, pan, place)
                };
                assert_eq!(add(1.5, &mut place), crate::CHIFF_ERROR_INVALID_PAN);
                assert_eq!(add(pan, &mut place), CHIFF_OK, "{}", last_error());
                let part = Part::track(&rust, part).unwrap();
                want.add(part.gain_db(3.0).pan(pan)).unwrap();
            }
            assert_eq!(
                chiff_timeline_add_audio(timeline, sound, 100, 0.0, -0.5),
                CHIFF_OK
            );
            // Asked for after parts are added, it holds for them too.
            assert_eq!(chiff_timeline_stereo(timeline, 8.0, 400), CHIFF_OK);
            let part = Part::audio([0.9; 40], RATE).unwrap();
            want.add(part.at(Micros(100)).pan(-0.5)).unwrap();
            render(timeline);
            assert_eq!(chiff_timeline_samples(timeline), want.samples());
            assert_eq!(chiff_mixer_new(timeline, &mut mixer), CHIFF_OK);
            assert_eq!(chiff_mixer_channels(mixer), 2);
            assert_eq!(chiff_mixer_channels(ptr::null()), 0);
        }
        while want.render_next(0).unwrap() {}
        let mut all = vec![0.0; 2 * want.samples() as usize];
        assert_eq!(want.mixer().fill(&mut all), all.len());
        let mut got = vec![f32::NAN; all.len()];
        // SAFETY: live handles, a buffer of its length; each handle freed
        // once.
        unsafe {
            let count = chiff_mixer_fill(mixer, got.as_mut_ptr(), got.len());
            assert_eq!(count, got.len());
            assert_eq!(chiff_mixer_position(mixer), want.samples());
            chiff_mixer_free(mixer);
            chiff_audio_free(sound);
            chiff_timeline_free(timeline);
            chiff_session_free(session);
        }
        assert_eq!(bits(&got), bits(&all));
    }
}
