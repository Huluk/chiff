//! MIDI files through C: a file's parts returned as JSON, as tracks to add to
//! a timeline. Nothing is planned or rendered.

use std::ffi::{c_char, c_int};

use crate::session::{UNKNOWN, text};
use crate::written::{free, put};
use crate::{CHIFF_ERROR_NULL_ARGUMENT, Failure};

/// Reads the MIDI file of the `len` bytes at `bytes` and puts it into `out`:
/// a JSON object with its bars and its parts as tracks, played by the
/// instruments `choices` names, or for null by those of the file.
///
/// # Safety
///
/// - `bytes` is null or points to `len` bytes, at most `isize::MAX`, that stay
///   unchanged during the call.
/// - `choices` is null or points to a NUL-terminated string that stays
///   unchanged during the call.
/// - `out` is null or points to a `char *` writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_midi_read(
    bytes: *const u8,
    len: usize,
    choices: *const c_char,
    out: *mut *mut c_char,
) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    unsafe {
        put(out, &mut wrong, || {
            if bytes.is_null() {
                return Err(Failure::new(CHIFF_ERROR_NULL_ARGUMENT, "bytes is NULL"));
            }
            let bytes = std::slice::from_raw_parts(bytes, len);
            let choices = match choices.is_null() {
                true => None,
                false => Some(text(choices, "choices")?),
            };
            chiff_json::midi_json(bytes, choices)
        })
    }
}

/// Frees what [`chiff_midi_read`] put into its `out`; nothing for null.
///
/// # Safety
///
/// `file` is null or what that function put there, unchanged and not freed
/// since.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_midi_free(file: *mut c_char) {
    // SAFETY: the contract above is `free`'s.
    unsafe { free(file) }
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};
    use std::ptr;

    use serde_json::Value;

    use super::*;
    use crate::tests::last_error;
    use crate::{CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_MIDI, CHIFF_OK};

    /// A quarter of C4 on a violin.
    const FILE: &[u8] = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0f\
        \0\xc0\x28\0\x90\x3c\x50\x60\x80\x3c\0\0\xff\x2f\0";

    fn read(bytes: Option<&[u8]>, choices: Option<&str>) -> (c_int, Option<Value>) {
        let choices = choices.map(|c| CString::new(c).unwrap());
        let mut out = ptr::dangling_mut();
        // SAFETY: a slice, a C string and a local; what is put out is freed
        // once.
        unsafe {
            let code = chiff_midi_read(
                bytes.map_or(ptr::null(), <[u8]>::as_ptr),
                bytes.map_or(0, <[u8]>::len),
                choices.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
                &mut out,
            );
            let file = (!out.is_null())
                .then(|| serde_json::from_slice(CStr::from_ptr(out).to_bytes()).unwrap());
            chiff_midi_free(out);
            (code, file)
        }
    }

    #[test]
    fn reads_a_file_into_tracks() {
        let (code, file) = read(Some(FILE), None);
        let file = file.unwrap();
        assert_eq!(code, CHIFF_OK);
        assert_eq!(file["parts"][0]["program"], 40);
        assert_eq!(file["parts"][0]["track"], Value::Null);
        let choices = r#"{"instruments": [{"flute": {}}]}"#;
        let (code, file) = read(Some(FILE), Some(choices));
        assert_eq!(code, CHIFF_OK);
        let track = chiff_json::track(&file.unwrap()["parts"][0]["track"].to_string());
        assert_eq!(track.unwrap().events.len(), 1);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        for (bytes, choices, code, says) in [
            (None, None, CHIFF_ERROR_NULL_ARGUMENT, "bytes is NULL"),
            (
                Some(&FILE[..30]),
                None,
                CHIFF_ERROR_INVALID_MIDI,
                "MIDI file cut short",
            ),
            (Some(FILE), Some("{"), CHIFF_ERROR_BAD_JSON, "choices: "),
        ] {
            assert_eq!(read(bytes, choices), (code, None));
            assert!(last_error().starts_with(says), "{}", last_error());
        }
        // SAFETY: a slice and nulls.
        let code =
            unsafe { chiff_midi_read(FILE.as_ptr(), FILE.len(), ptr::null(), ptr::null_mut()) };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
        assert_eq!(last_error(), "out is NULL");
        // SAFETY: null.
        unsafe { chiff_midi_free(ptr::null_mut()) };
    }
}
