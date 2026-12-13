//! Winit 0.30 sends both Windows pen and finger contacts as WindowEvent::Touch.
//! Resolve the device on down, while Windows still owns the pointer ID.
//! Never infer a pen from pressure alone. Touchscreens can report force too.
use xilem::masonry::core::pointer::PointerId;

#[cfg(windows)]
use windows_sys::Win32::UI::{Input::Pointer::GetPointerType, WindowsAndMessaging::PT_PEN};

#[cfg(any(windows, test))]
fn native_id(id: PointerId) -> Option<u32> {
    // ui-events-winit 0.3 adds one to make the ID nonzero.
    u32::try_from(id.get_inner().get() - 1).ok()
}

#[cfg(windows)]
pub(super) fn is_pen(id: PointerId) -> bool {
    let Some(id) = native_id(id) else {
        return false;
    };
    let mut kind = 0;
    // SAFETY: GetPointerType writes one POINTER_INPUT_TYPE synchronously.
    // The output lives for the call and is only inspected on success.
    let ok = unsafe { GetPointerType(id, &mut kind) };
    ok != 0 && kind == PT_PEN
}

#[cfg(not(windows))]
pub(super) fn is_pen(_: PointerId) -> bool {
    false
}

#[test]
fn translated_id_round_trips_without_truncating() {
    assert_eq!(native_id(PointerId::new(43).unwrap()), Some(42));
    assert_eq!(native_id(PointerId::new(u64::MAX).unwrap()), None);
}
