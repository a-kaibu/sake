use proptest::prelude::*;
use sake_raster::geom::Point;
use sake_winapi::args::Hwnd;

use super::{Pressed, Receiver, doubles, pointed};
use crate::hit::answer::Hit;
use crate::input::Click;
use sake_host::Button;
use crate::message::{Msg, TickCount};

fn any_button() -> impl Strategy<Value = Button> {
    prop_oneof![Just(Button::Left), Just(Button::Right)]
}

proptest! {
    /// 二度押しの位置は、前の位置から -2・-1・0・1 だけずれた所 (縦と横のそれぞれ)。
    #[test]
    fn a_double_click_is_a_second_press_near_in_time_and_space(
        x in -1000i32..1000, y in -1000i32..1000, dx in -5i32..5, dy in -5i32..5,
        first in any::<u32>(), after in 0u32..1000, prior_button in any_button(), button in any_button(),
        window in 1u32..3, style in any::<u32>(), button_control in any::<bool>(), tracking_menu in any::<bool>(), code in prop_oneof![Just(1u32), Just(2u32)],
    ) {
        let prior = Click { button: prior_button, hwnd: Hwnd(1), time: TickCount::from_guest(first), pt: Point { x, y } };
        let now = Pressed { button, hwnd: Hwnd(window), time: TickCount::from_guest(first.wrapping_add(after)), pt: Point { x: x.saturating_add(dx), y: y.saturating_add(dy) } };
        let receiver = Receiver { class_style: style, button_control, tracking_menu };
        let offsets = [-2, -1, 0, 1];
        let takes = code == 2 || button_control || tracking_menu || (style >> 3) % 2 == 1;
        let expected = takes && prior_button == button && window == 1 && offsets.contains(&dx) && offsets.contains(&dy) && after <= 500;
        prop_assert_eq!(doubles(prior, now, Hit::of(code), receiver), expected);
    }

    #[test]
    fn the_low_word_is_the_hit_and_the_high_word_the_message(message in 0u32..0x1_0000, code in 0u32..0x1_0000) {
        let sent = Msg { hwnd: 1, message, wparam: 0, lparam: 0, time: TickCount::from_guest(0), pt: Point { x: 0, y: 0 } };
        prop_assert_eq!(pointed(&sent, Hit::of(code)), message.wrapping_mul(0x1_0000).wrapping_add(code));
    }
}
