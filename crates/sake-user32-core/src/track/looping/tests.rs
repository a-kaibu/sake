use proptest::prelude::*;
use sake_raster::geom::Point;

use super::{Looped, Pointer, looped, virtual_key};
use crate::message::{Msg, TickCount};
use crate::track::Key;

fn sent(message: u32, wparam: u64) -> Msg {
    Msg { hwnd: 1, message, wparam, lparam: 0, time: TickCount::from_guest(0), pt: Point { x: 0, y: 0 } }
}

proptest! {
    /// キー (0x100..0x108) とマウス (0x200..0x20F) の範囲の番号は、WM_DEADCHAR の類と範囲の外の外れを除いて手続きへ送らない。
    #[test]
    fn keys_and_mouse_messages_are_consumed_by_the_loop(message in prop_oneof![0x100u32..0x110, 0x1F0u32..0x220, Just(0x12), any::<u32>()], wparam in any::<u64>()) {
        let kept = [0x12, 0x100, 0x101, 0x102, 0x104, 0x105, 0x106].contains(&message) || (0x200..0x20F).contains(&message);
        prop_assert_eq!(looped(&sent(message, wparam)) != Looped::Dispatch, kept);
    }

    #[test]
    fn a_character_is_the_low_part_or_the_largest(wparam in any::<u64>()) {
        let expected = u16::try_from(wparam).unwrap_or(u16::MAX);
        prop_assert_eq!(looped(&sent(0x102, wparam)), Looped::Char(expected));
    }

    #[test]
    fn only_the_six_virtual_keys_move_the_menu(code in 0u32..0x100) {
        let keys = [(0x0D, Key::Enter), (0x1B, Key::Escape), (0x25, Key::Left), (0x26, Key::Up), (0x27, Key::Right), (0x28, Key::Down)];
        prop_assert_eq!(virtual_key(code), keys.iter().find(|(of, _)| *of == code).map(|(_, key)| *key));
    }
}

#[test]
fn mouse_messages_keep_their_kind() {
    assert_eq!(looped(&sent(0x200, 0)), Looped::Pointer(Pointer::Move));
    assert_eq!(looped(&sent(0x201, 0)), Looped::Pointer(Pointer::Press));
    assert_eq!(looped(&sent(0x202, 0)), Looped::Pointer(Pointer::Release));
    assert_eq!(looped(&sent(0x203, 0)), Looped::Nothing);
}
