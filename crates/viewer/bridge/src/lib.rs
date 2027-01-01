//! What stands between Python and the work: no error may close the app.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

pub mod spent;

/// All went well; any other answer: nothing in the output may be used, Python works it out.
pub const DONE: i32 = 0;
/// A pointer was null or not aligned, or lengths did not fit together.
pub const REFUSED: i32 = 1;
/// An error inside.
pub const FAILED: i32 = 2;

/// Do *work*; None from it means that the input was refused.
pub fn guarded(work: impl FnOnce() -> Option<()>) -> i32 {
    match catch_unwind(AssertUnwindSafe(|| spent::counted(work))) {
        Ok(Some(())) => DONE,
        Ok(None) => REFUSED,
        Err(_) => FAILED,
    }
}

/// *count* values at *data*; None where that cannot be.
///
/// # Safety
/// The caller keeps the memory alive and unchanged as long as the slice is used.
pub unsafe fn read<'a, T>(data: *const T, count: usize) -> Option<&'a [T]> {
    if count == 0 {
        return Some(&[]);
    }
    if data.is_null() || !data.is_aligned() || count > isize::MAX as usize / size_of::<T>().max(1) {
        return None;
    }
    Some(unsafe { slice::from_raw_parts(data, count) })
}

/// The same to write to.
///
/// # Safety
/// As for `read`, and nobody else may look at it meanwhile.
pub unsafe fn write<'a, T>(data: *mut T, count: usize) -> Option<&'a mut [T]> {
    if count == 0 {
        return Some(&mut []);
    }
    if data.is_null() || !data.is_aligned() || count > isize::MAX as usize / size_of::<T>().max(1) {
        return None;
    }
    Some(unsafe { slice::from_raw_parts_mut(data, count) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_is_told_and_does_not_get_out() {
        assert_eq!(guarded(|| Some(())), DONE);
        assert_eq!(guarded(|| None), REFUSED);
        assert_eq!(guarded(|| panic!("inside")), FAILED);
    }

    #[test]
    fn a_null_pointer_is_refused_and_nothing_at_all_is_empty() {
        assert!(unsafe { read::<f32>(std::ptr::null(), 4) }.is_none());
        assert_eq!(unsafe { read::<f32>(std::ptr::null(), 0) }, Some(&[][..]));
    }
}
