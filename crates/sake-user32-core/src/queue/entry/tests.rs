use proptest::prelude::*;
use sake_host::Button;
use sake_input_core::key::Vk;
use sake_winapi::args::Hwnd;

use super::super::tests::{empty, msg};
use crate::input::{Click, Kind, Queued, WM_KEYDOWN};
use crate::keys::{Keys, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};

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
