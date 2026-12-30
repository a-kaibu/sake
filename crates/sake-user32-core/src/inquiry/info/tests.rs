//! ウィンドウの欄とクラスの名前を尋ねる関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Hwnd};
use sake_winapi::guest::Va;

use super::super::tests::{AT, TOP, World, value};
use super::{get_window_info, real_get_window_class_a, real_get_window_class_w};

proptest! {
    /// cbSize の後ろを全て書き、活性の印はそのウィンドウだけ。cbSize が違っても書く。
    #[test]
    fn window_info_fills_the_fields(size in prop_oneof![Just(60u32), 0u32..100]) {
        let mut world = World::new(&[size], false);
        prop_assert_eq!(value(get_window_info(world.state(), (TOP, Va::new(AT)))), Some(1));
        prop_assert_eq!((world.word(0), world.word(44), world.word(52)), (size, 1, 0));
        prop_assert_eq!(world.word(56), 0x0500_C001);
        prop_assert_eq!(world.word(60), 0xAAAA_AAAA);
        prop_assert_eq!(value(get_window_info(world.state(), (Hwnd(0x999), Va::new(AT)))), Some(0));
    }

    /// 大きさ -1 まで写し、0 と 1 は何も返さない。
    #[test]
    fn real_class_names_are_cut_to_the_buffer(size in 0u32..10, wide in any::<bool>()) {
        let mut world = World::new(&[], false);
        let args = (TOP, Va::new(AT), DataLength(size));
        let answer = if wide { real_get_window_class_w(world.state(), args) } else { real_get_window_class_a(world.state(), args) };
        let count = if size < 2 { 0 } else { size.saturating_sub(1).min(4) };
        prop_assert_eq!(value(answer), Some(count));
        if count > 0 {
            prop_assert_eq!(world.byte(0), b'N');
        } else if size == 0 || wide {
            prop_assert_eq!(world.byte(0), 0xAA);
        } else {
            prop_assert_eq!(world.byte(0), 0);
        }
    }
}
