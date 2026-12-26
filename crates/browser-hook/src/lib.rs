//! The hook's entry point, from its C++: LinXTerm loads this library from the browser component
//! and calls it with the profile whose requests are to be decided, and its own decision function.
use std::ffi::c_void;

type Decide = unsafe extern "C" fn(
    *const u8,
    usize,
    *const u8,
    usize,
    *const u8,
    usize,
    *const u8,
    usize,
    i32,
    *mut u8,
    usize,
    *mut usize,
) -> i32;

extern "C" {
    fn linxterm_hook_attach_impl(profile: *mut c_void, decide: Option<Decide>) -> i32;
}

/// Puts LinXTerm's decisions on the requests of `profile`, a QQuickWebEngineProfile. 1 when done.
///
/// # Safety
/// `profile` must be a live QObject on the thread that owns it.
#[no_mangle]
pub unsafe extern "C" fn linxterm_hook_attach(profile: *mut c_void, decide: Option<Decide>) -> i32 {
    linxterm_hook_attach_impl(profile, decide)
}

/// The version of this hook's way of being called.
#[no_mangle]
pub extern "C" fn linxterm_hook_version() -> i32 {
    1
}
