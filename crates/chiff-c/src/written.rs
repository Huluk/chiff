//! JSON handed to C: put into an `out` of the caller's, and freed.

use std::ffi::{CString, c_char, c_int};
use std::ptr;

use crate::session::{ChiffErrorPlace, guarded_at};
use crate::{CHIFF_ERROR_NULL_ARGUMENT, CHIFF_ERROR_OTHER, CHIFF_OK, Failure, fail};

/// Puts into `out` the JSON `write` returns, or null, with the place of the
/// failure in `wrong`.
///
/// # Safety
///
/// `out` is null or points to a `char *` writable during the call.
pub(crate) unsafe fn put(
    out: *mut *mut c_char,
    wrong: &mut ChiffErrorPlace,
    write: impl FnOnce() -> Result<String, Failure>,
) -> c_int {
    if out.is_null() {
        return fail(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into());
    }
    // SAFETY: not null and writable, by the contract above.
    unsafe { out.write(ptr::null_mut()) };
    let written = guarded_at(wrong, || {
        CString::new(write()?).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
    });
    match written {
        Ok(json) => {
            // SAFETY: as above.
            unsafe { out.write(json.into_raw()) };
            CHIFF_OK
        }
        Err(code) => code,
    }
}

/// Frees what [`put`] put into an `out`; nothing for null.
///
/// # Safety
///
/// `json` is null or what [`put`] put there, unchanged and not freed since.
pub(crate) unsafe fn free(json: *mut c_char) {
    if !json.is_null() {
        // SAFETY: a CString released by `put`, by the contract.
        drop(unsafe { CString::from_raw(json) });
    }
}
