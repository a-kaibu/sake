use proptest::prelude::*;
use sake_winapi::args::{Coord, Extent, Flags, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::*;
use crate::testing::windows_in;
use crate::window::Family;

const WINDOW: Hwnd = Hwnd(0x20);

proptest! {
    #[test]
    fn a_batch_takes_what_is_deferred(count in any::<u32>(), other in 0x30_u32..0x40, x in any::<i32>(), flags in any::<u32>()) {
        let windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        let mut batches = Batches::default();
        let begun = begin(View { batches: &mut batches, windows: &windows }, (Number(count),));
        if count.cast_signed() < 0 {
            prop_assert_eq!(begun, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
            return Ok(());
        }
        let handle = batches.begin().map(|handle| handle.wrapping_sub(1));
        prop_assert!(handle.is_some());
        let handle = handle.unwrap_or_default();
        prop_assert_eq!(begun, Ok(Answer::new(handle)));
        let asked = |hwnd: Hwnd, batch: u32| (Number(batch), hwnd, Hwnd(0), Coord(x), Coord(0), Extent(1), Extent(1), Flags(flags));
        let absent = defer(View { batches: &mut batches, windows: &windows }, asked(WINDOW, handle.wrapping_add(8)));
        prop_assert_eq!(absent, Ok(Answer::fail(WinError::INVALID_DWP_HANDLE, 0)));
        let gone = defer(View { batches: &mut batches, windows: &windows }, asked(Hwnd(other), handle));
        prop_assert_eq!(gone, Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0)));
        let kept = defer(View { batches: &mut batches, windows: &windows }, asked(WINDOW, handle));
        prop_assert_eq!(kept, Ok(Answer::new(handle)));
        let entries = batches.end(handle);
        let expected = Deferred { hwnd: WINDOW, after: 0, given: [x.cast_unsigned(), 0, 1, 1], flags };
        prop_assert_eq!(entries, Some(vec![expected]));
    }
}
