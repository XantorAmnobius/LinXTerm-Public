//! Drawing on the pictures Qt makes for agents, from agent_notes.h.

/// Draws what `notes` (JSON) says on a picture of 32-bit pixels: false when either cannot be read.
///
/// # Safety
/// `pixels` must be writable for `stride * height` bytes and `notes` readable for `notes_len`, and
/// nothing else may use either during the call.
#[no_mangle]
pub unsafe extern "C" fn linxterm_agent_notes(
    pixels: *mut u8,
    width: usize,
    height: usize,
    stride: usize,
    notes: *const u8,
    notes_len: usize,
) -> bool {
    use linxterm_core::agent_picture::{Canvas, Notes};
    let Some(size) = stride.checked_mul(height) else {
        return false;
    };
    if pixels.is_null() || notes.is_null() {
        return false;
    }
    let notes = unsafe { std::slice::from_raw_parts(notes, notes_len) };
    let Ok(notes) = serde_json::from_slice::<Notes>(notes) else {
        return false;
    };
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels, size) };
    Canvas::new(pixels, width, height, stride)
        .map(|mut canvas| canvas.draw(&notes))
        .is_ok()
}
