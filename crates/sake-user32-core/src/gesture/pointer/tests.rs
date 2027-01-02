//! ポインターの番号と装置を受ける関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Ptr;
use sake_winapi::word::FALSE;

use super::{get_pointer_device_properties, get_pointer_input_transform, get_raw_pointer_device_data, no_pointer_2, no_pointer_3, no_pointer_4, no_touchpad_2, no_touchpad_3, skip_pointer_frame_messages};

proptest! {
    /// どの番号のポインターも無い。
    #[test]
    fn no_pointer_is_found(id in any::<u32>(), at in any::<u32>()) {
        let (id, at) = (Number(id), Ptr::new(u64::from(at)));
        let answers = [
            no_pointer_2((), (id, at)),
            no_pointer_3((), (id, at, at)),
            no_pointer_4((), (id, at, at, at)),
            get_raw_pointer_device_data((), (id, id, id, at, at)),
            get_pointer_input_transform((), (id, id, at)),
        ];
        for answer in answers {
            prop_assert!(matches!(answer, Ok(answer) if answer.value == FALSE && answer.error == Some(WinError::INVALID_PARAMETER)));
        }
        for answer in [no_touchpad_2((), (id, at)), no_touchpad_3((), (id, at, at))] {
            prop_assert!(matches!(answer, Ok(answer) if answer.value == FALSE && answer.error == Some(WinError::NOT_SUPPORTED)));
        }
    }

    /// 番号 0 だけが引数の誤り。
    #[test]
    fn skipping_asks_for_a_pointer_id(id in 0..4u32) {
        let want = if id == 0 { WinError::INVALID_PARAMETER } else { WinError::ACCESS_DENIED };
        let answer = skip_pointer_frame_messages((), (Number(id),));
        prop_assert!(matches!(answer, Ok(answer) if answer.error == Some(want)));
    }

    /// 装置と数の受け取り先が要り、あっても装置は無い。
    #[test]
    fn properties_need_a_device_and_a_count(device in 0..3u32, count in 0..3u32) {
        let want = if device == 0 || count == 0 { WinError::INVALID_PARAMETER } else { WinError::INVALID_HANDLE };
        let answer = get_pointer_device_properties((), (Handle(device), Ptr::new(u64::from(count)), Ptr::new(0)));
        prop_assert!(matches!(answer, Ok(answer) if answer.error == Some(want) && answer.value == FALSE));
    }
}
