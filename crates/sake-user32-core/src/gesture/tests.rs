//! 触れる装置の無い機械の答えの性質。

use proptest::prelude::*;
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::portable::{GestureInfoAt, TouchInputsAt};
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::{
    Rotation, View, close_input_handle, get_auto_rotation_state, get_gesture_info, get_pointer_device_rects, get_rotation_preferences,
    get_touch_input_info, himetric_of, set_rotation_preferences,
};
use crate::testing::{guest_of, memory_at, no_strays, windows_of};

proptest! {
    /// 向きの 4 ビットだけが回転の好みになり、読むと同じ値。
    #[test]
    fn only_four_orientation_bits_are_preferences(value in any::<u32>()) {
        prop_assert_eq!(Rotation::preferred(value).map(Rotation::bits), (value < 16).then_some(value));
    }

    /// どのハンドルも開いていない。
    #[test]
    fn no_handle_is_open(handle in any::<u32>(), count in any::<u32>(), size in 0..64u32) {
        let closed = close_input_handle((), (Handle(handle),));
        prop_assert!(matches!(closed, Ok(answer) if answer.value == FALSE));
        let read = get_touch_input_info((), (Handle(handle), Number(count), TouchInputsAt::narrow(Va::new(1)), Number(size)));
        prop_assert!(matches!(read, Ok(answer) if answer.value == FALSE));
    }

    /// 長い長さの HIMETRIC は短くならず、主な画面の値は測った値。
    #[test]
    fn only_the_primary_device_has_rects(pixels in 0..100_000i32) {
        prop_assert!(himetric_of(pixels) <= himetric_of(pixels.saturating_add(1)));
        prop_assert_eq!((himetric_of(1024), himetric_of(768)), (27093, 20320));
    }
}

proptest! {
    /// GESTUREINFO は大きさの欄が合うときだけハンドルの誤りになる。
    #[test]
    fn gesture_info_checks_its_size(size in 40..56u32) {
        let mut memory = memory_at(0x100, &[size]);
        let answer = get_gesture_info(guest_of(&mut memory), (Handle(0), GestureInfoAt::narrow(Va::new(0x100))));
        let want = if size == 48 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER };
        prop_assert!(matches!(answer, Ok(answer) if answer.error == Some(want)));
    }

    /// 主な画面の装置だけが二つの長方形を書く。
    #[test]
    fn only_the_primary_screen_writes_rects(device in any::<u32>(), width in 1..4000i32) {
        let windows = windows_of(&[]);
        let mut rotation = Rotation::default();
        let mut memory = memory_at(0x100, &[0; 8]);
        let view = View { windows: &windows, strays: no_strays(), screen: sake_geom::Size { width, height: 768 }, rotation: &mut rotation, guest: guest_of(&mut memory) };
        let answer = get_pointer_device_rects(view, (Handle(device), Ptr::new(0x100), Ptr::new(0x110)));
        let primary = device == u32::MAX;
        prop_assert!(matches!(answer, Ok(answer) if answer.value == u32::from(primary)));
        let written = memory.get(&0x118).copied();
        prop_assert_eq!(written, Some(if primary { width.to_le_bytes()[0] } else { 0 }));
    }

    /// 受けた好みは読み返せて、受けない値は好みを変えない。回転の状態は検出器の無い値。
    #[test]
    fn a_preference_is_read_back(first in 0..16u32, second in any::<u32>()) {
        let windows = windows_of(&[]);
        let mut rotation = Rotation::default();
        let mut memory = memory_at(0x100, &[0; 2]);
        for value in [first, second] {
            let view = View { windows: &windows, strays: no_strays(), screen: sake_geom::Size { width: 1, height: 1 }, rotation: &mut rotation, guest: guest_of(&mut memory) };
            prop_assert!(set_rotation_preferences(view, (Number(value),)).is_ok());
        }
        let view = View { windows: &windows, strays: no_strays(), screen: sake_geom::Size { width: 1, height: 1 }, rotation: &mut rotation, guest: guest_of(&mut memory) };
        prop_assert!(get_rotation_preferences(view, (Ptr::new(0x100),)) == Ok(Answer::new(TRUE)));
        let kept = if second < 16 { second } else { first };
        prop_assert_eq!(memory.get(&0x100).copied(), Some(kept.to_le_bytes()[0]));
        prop_assert!(get_auto_rotation_state(guest_of(&mut memory), (Ptr::new(0x104),)) == Ok(Answer::new(TRUE)));
        prop_assert_eq!(memory.get(&0x104).copied(), Some(0x10));
    }
}
