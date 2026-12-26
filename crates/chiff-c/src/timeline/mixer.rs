//! Mixers: the play heads on a timeline.

use std::ffi::c_int;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{ptr, slice};

use chiff::Mixer;

use super::{ChiffTimeline, free, make, null};

/// A play head on a piece: `chiff::Mixer`.
pub struct ChiffMixer(Mixer);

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
