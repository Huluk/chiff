//! C interface to chiff.
//!
//! `include/chiff.h` declares these functions for C; it is written by
//! hand and must be kept in step with this file.

use std::ffi::{CStr, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use chiff::Renderer;

mod request;

/// Measured data for the renderer. No data exists yet: only a null
/// pointer is accepted where it is asked for.
#[repr(C)]
pub struct ChiffData {
    _private: [u8; 0],
}

/// Samples rendered by `chiff_render`, owned by chiff until passed to
/// `chiff_free`.
#[repr(C)]
pub struct ChiffSamples {
    pub samples: *mut f32,
    pub len: usize,
}

const OK: c_int = 0;
const FAILED: c_int = 1;

/// Renders the sound described by `json` at `sample_rate` into `out`.
///
/// Returns 0 on success, with `out` holding the sound's samples, which
/// the caller passes to `chiff_free` once done with them; a sound of no
/// samples is held as none: a null `samples` field and a `len` of 0.
/// Returns a non-zero value if `json` or `out` is null, if `data` is not
/// null (it is not read), if the request cannot be read or if the sound
/// cannot be rendered (an error of `chiff`); `out`, where not null, then
/// holds no samples.
///
/// # Safety
///
/// - `json` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `out` is null or points to a `ChiffSamples` writable during the
///   call. What it held before is overwritten, not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_render(
    json: *const c_char,
    sample_rate: u32,
    data: *const ChiffData,
    out: *mut ChiffSamples,
) -> c_int {
    if out.is_null() {
        return FAILED;
    }
    // SAFETY: out is not null and writable, by the contract above.
    unsafe {
        out.write(ChiffSamples {
            samples: ptr::null_mut(),
            len: 0,
        });
    }
    if json.is_null() || !data.is_null() {
        return FAILED;
    }
    // SAFETY: json is not null and NUL-terminated, by the contract above.
    let json = unsafe { CStr::from_ptr(json) };
    let rendered = catch_unwind(AssertUnwindSafe(|| render(json, sample_rate)));
    let Ok(Some(samples)) = rendered else {
        return FAILED;
    };
    if samples.is_empty() {
        return OK;
    }
    let len = samples.len();
    let samples = Box::into_raw(samples.into_boxed_slice()).cast::<f32>();
    // SAFETY: as above.
    unsafe { out.write(ChiffSamples { samples, len }) };
    OK
}

fn render(json: &CStr, sample_rate: u32) -> Option<Vec<f32>> {
    let sound = request::parse(json.to_str().ok()?).ok()?;
    let samples = Renderer::new(sample_rate).ok()?.render(&sound).ok()?;
    Some(samples.samples)
}

/// Frees the samples `chiff_render` put into `samples` and sets it to
/// hold none (a null `samples` field, a `len` of 0). Does nothing if
/// `samples` is null or holds none: a `ChiffSamples` whose `samples`
/// field is null holds none, whatever its `len` field holds.
///
/// # Safety
///
/// `samples` is null or points to a writable `ChiffSamples` whose
/// `samples` field is either null (its `len` field is then not read and
/// may be uninitialised) or exactly what a successful `chiff_render` put
/// there, with its `len` beside it, not freed since.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_free(samples: *mut ChiffSamples) {
    if samples.is_null() {
        return;
    }
    // SAFETY: samples is not null and its samples field initialised, by
    // the contract above; the len field is not read.
    let held = unsafe { (&raw const (*samples).samples).read() };
    if held.is_null() {
        return;
    }
    // SAFETY: samples holds what chiff_render put there and is writable,
    // by the contract above.
    let len = unsafe {
        samples.replace(ChiffSamples {
            samples: ptr::null_mut(),
            len: 0,
        })
    }
    .len;
    // SAFETY: by the contract above, the pointer and length are those of
    // the boxed slice chiff_render released, not freed since.
    drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(held, len)) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiff::{Instrument, Micros, Note, PlainTone, Sound};

    fn render_c(json: &CStr, sample_rate: u32) -> (c_int, ChiffSamples) {
        let mut out = ChiffSamples {
            samples: ptr::dangling_mut(),
            len: 7,
        };
        // SAFETY: json is a C string, data null, out a local.
        let status = unsafe { chiff_render(json.as_ptr(), sample_rate, ptr::null(), &mut out) };
        (status, out)
    }

    #[test]
    fn renders_as_the_rust_api_and_frees() {
        let (status, mut out) = render_c(
            c"{\"Note\": {\"instrument\": {\"PlainTone\": {}}, \"hz\": 261.6255653005986,
                \"length\": 300000, \"seed\": 5}}",
            44_100,
        );
        let expected = Renderer::new(44_100)
            .unwrap()
            .render(&Sound::Note(
                Note::new(
                    Instrument::PlainTone(PlainTone::default()),
                    261.625_565_300_598_6,
                    Micros(300_000),
                )
                .seed(5),
            ))
            .unwrap()
            .samples;
        assert_eq!(status, OK);
        assert!(!expected.is_empty());
        // SAFETY: a successful render's samples and length.
        let got = unsafe { std::slice::from_raw_parts(out.samples, out.len) };
        let bits = |s: &[f32]| s.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(got), bits(&expected));
        // SAFETY: what the render put there, then nothing; then null.
        unsafe {
            chiff_free(&mut out);
            assert!(out.samples.is_null());
            assert_eq!(out.len, 0);
            chiff_free(&mut out);
            chiff_free(ptr::null_mut());
        }
    }

    #[test]
    fn renders_an_empty_sound_as_no_samples() {
        let (status, mut out) = render_c(
            c"{\"Note\": {\"instrument\": {\"PlainTone\": {}}, \"hz\": 440, \"length\": 1}}",
            48_000,
        );
        assert_eq!(status, OK);
        assert!(out.samples.is_null() && out.len == 0);
        // SAFETY: what the render put there.
        unsafe { chiff_free(&mut out) };
    }

    #[test]
    fn frees_nothing_and_writes_nothing_for_null_samples() {
        let mut held = ChiffSamples {
            samples: ptr::null_mut(),
            len: 7,
        };
        // SAFETY: a local holding no samples.
        unsafe { chiff_free(&mut held) };
        assert!(held.samples.is_null());
        assert_eq!(held.len, 7);
    }

    #[test]
    fn fails_with_no_samples() {
        let tone =
            c"{\"Note\": {\"instrument\": {\"PlainTone\": {}}, \"hz\": 440, \"length\": 1000}}";
        let failing = [
            (c"", 48_000),
            (c"{", 48_000),
            (c"{\"Note\": {}}", 48_000),
            (
                c"{\"Note\": {\"instrument\": {\"Piano\": {}}, \"hz\": 440, \"length\": 1000}}",
                48_000,
            ),
            (c"\xff", 48_000),
            (tone, 4_000),
            (
                c"{\"Note\": {\"instrument\": {\"PlainTone\": {}}, \"hz\": 30000, \"length\": 1000}}",
                48_000,
            ),
        ];
        for (json, rate) in failing {
            let (status, out) = render_c(json, rate);
            assert_ne!(status, OK, "{json:?}");
            assert!(out.samples.is_null() && out.len == 0, "{json:?}");
        }
        let sentinel = || ChiffSamples {
            samples: ptr::dangling_mut(),
            len: 7,
        };
        let mut out = sentinel();
        let data = ptr::dangling::<ChiffData>();
        // SAFETY: null json or a non-null data pointer are rejected before
        // either is read; out is a local; a null out is rejected.
        unsafe {
            assert_ne!(chiff_render(ptr::null(), 48_000, ptr::null(), &mut out), OK);
            assert!(out.samples.is_null() && out.len == 0);
            out = sentinel();
            assert_ne!(chiff_render(tone.as_ptr(), 48_000, data, &mut out), OK);
            assert!(out.samples.is_null() && out.len == 0);
            assert_ne!(
                chiff_render(tone.as_ptr(), 48_000, ptr::null(), ptr::null_mut()),
                OK
            );
        }
    }

    #[test]
    fn ships_the_notice_of_chiff() {
        assert_eq!(
            include_bytes!("../NOTICE").as_slice(),
            include_bytes!("../../chiff/NOTICE").as_slice(),
        );
    }
}
