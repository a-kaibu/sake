use proptest::prelude::*;
use sake_geom::{Point, Rect};
use sake_host::Button;
use sake_input_core::key::Vk;
use sake_winapi::args::Hwnd;

use super::super::tests::{empty, msg};
use crate::input::{Click, Kind, Queued, WM_KEYDOWN};
use crate::keys::{Keys, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use crate::mapping::point_word;
use crate::message::signed;

fn kind() -> impl Strategy<Value = Kind> {
    let button = prop_oneof![Just(Button::Left), Just(Button::Right), Just(Button::Middle)];
    prop_oneof![
        (any::<bool>(), proptest::option::of(any::<u16>())).prop_map(|(down, packet)| Kind::Key { side: None, down, packet }),
        proptest::option::of((button, any::<bool>())).prop_map(|button| Kind::Mouse { button, captured: false }),
        Just(Kind::Leave),
    ]
}

proptest! {
    #[test]
    fn a_passed_input_is_aimed_below(targets in proptest::collection::vec(1..4_u32, 1..8), pick in any::<prop::sample::Index>(), at in (-500i32..500, -500i32..500), corner in (-200i32..200, -200i32..200)) {
        let mut queue = empty();
        for (serial, &hwnd) in (0_u64..).zip(&targets) {
            let mut message = msg(hwnd, 0x0201, 1, 0);
            message.pt = Point { x: at.0, y: at.1 };
            queue.push_input(Queued { serial, message, kind: Kind::Mouse { button: None, captured: false }, extra: 0 });
        }
        let before: Vec<Queued> = queue.input().iter().copied().collect();
        let serial = u64::try_from(pick.index(before.len())).unwrap();
        let client = Rect { left: corner.0, top: corner.1, right: corner.0.saturating_add(100), bottom: corner.1.saturating_add(100) };
        queue.aim_below(serial, (Hwnd(9), client));
        for (now, was) in queue.input().iter().zip(&before) {
            let mut expected = *was;
            if was.serial == serial {
                expected.message.hwnd = 9;
                expected.message.lparam = signed(point_word(Point { x: at.0.saturating_sub(corner.0), y: at.1.saturating_sub(corner.1) }));
            }
            prop_assert_eq!(*now, expected);
        }
    }

    #[test]
    fn taken_input_updates_the_keys_and_the_click(taken in proptest::collection::vec((kind(), 0..256_u64, 1..4_u32, any::<bool>()), 0..24)) {
        let mut queue = empty();
        let mut keys = Keys::default();
        let (mut packet, mut click) = (0, None);
        for (serial, (kind, wparam, hwnd, double)) in (0_u64..).zip(taken) {
            let entry = Queued { serial, message: msg(hwnd, WM_KEYDOWN, wparam, 0), kind, extra: 0 };
            queue.push_input(entry);
            queue.take_input(&entry, double);
            match kind {
                Kind::Key { side, down, packet: unit } => {
                    keys.press_sync(Vk(u8::try_from(wparam).unwrap_or(u8::MAX)), side, down);
                    packet = unit.unwrap_or(packet);
                }
                Kind::Mouse { button: Some((button, down)), .. } => {
                    let vk = match button {
                        Button::Left => VK_LBUTTON,
                        Button::Right => VK_RBUTTON,
                        Button::Middle => VK_MBUTTON,
                    };
                    keys.press_sync(vk, None, down);
                    if down {
                        click = (!double).then_some(Click { button, hwnd: Hwnd(hwnd), time: entry.message.time, pt: entry.message.pt });
                    }
                }
                Kind::Mouse { button: None, .. } | Kind::Wheel { .. } | Kind::Leave | Kind::Raw(_) => {}
            }
            prop_assert!(queue.input().iter().all(|queued| queued.serial != serial));
            prop_assert_eq!(&queue.keys, &keys);
            prop_assert_eq!(queue.packet, packet);
            prop_assert_eq!(queue.click, click);
        }
    }
}
