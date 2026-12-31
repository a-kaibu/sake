use proptest::prelude::*;
use sake_input_core::dinput::custom::{self, Assignment, Custom};
use sake_user32_core::pointer::Travel;

use super::{Edition, Face, Gear, Kind, Objects, device, intern, mark_at, read_to};
use crate::device::Device;

/// 読んだ動きの合計を覚えるのはマウスだけ。
#[test]
fn only_a_mouse_remembers_its_travel() {
    let mut objects = Objects::default();
    let mouse = Kind::Device(Edition::Classic, Gear::Mouse(Travel::default()), Device::NEW);
    objects.insert(Face::Ansi, 0x100, Kind::Input(Edition::Eight));
    objects.insert(Face::Ansi, 0x200, mouse);
    objects.insert(Face::Ansi, 0x300, Kind::Device(Edition::Classic, Gear::Keyboard, Device::NEW));
    let travel = Travel { x: 3, y: -2, wheel: 120 };
    for addr in [0x100, 0x200, 0x300, 0x400] {
        mark_at(&mut objects, addr, travel);
    }
    let further = Travel { x: 4, y: 0, wheel: 120 };
    assert_eq!(read_to(&mut objects, 0x200, further), Some((Travel { x: 1, y: 2, wheel: 0 }, Travel { x: 1, y: 2, wheel: 0 })));
    assert_eq!(read_to(&mut objects, 0x300, further), None);
    mark_at(&mut objects, 0x200, travel);
    assert_eq!(objects.kind(0x200).and_then(Kind::gear), Some(Gear::Mouse(travel)));
    assert_eq!(objects.kind(0x300).and_then(Kind::gear), Some(Gear::Keyboard));
    assert_eq!(objects.kind(0x100), Some(Kind::Input(Edition::Eight)));
    assert!(device(&mut objects, 0x200).is_some() && device(&mut objects, 0x100).is_none());
}

/// 形式の一つ。
fn custom_of(size: u32) -> Custom {
    Assignment::new(custom::Kind::Mouse, custom::Header { flags: 2, size }).map(Assignment::finish).unwrap()
}

proptest! {
    /// 起点から読んだ動きは、差で、合計に積まれる。
    #[test]
    fn movement_is_read_from_the_mark(start in -100_i32..100, first in -100_i32..100, second in -100_i32..100) {
        let mut objects = Objects::default();
        objects.insert(Face::Ansi, 0x200, Kind::Device(Edition::Eight, Gear::Mouse(Travel::default()), Device::NEW));
        let at = |x| Travel { x, y: 0, wheel: 0 };
        mark_at(&mut objects, 0x200, at(start));
        let one = read_to(&mut objects, 0x200, at(first)).unwrap();
        let two = read_to(&mut objects, 0x200, at(second)).unwrap();
        prop_assert_eq!(one.0, at(first).since(at(start)));
        prop_assert_eq!(two.1, one.0.and(two.0));
    }

    /// 表の形式は、同じものが同じ番号になる。
    #[test]
    fn equal_formats_share_a_number(order in proptest::collection::vec(0_u32..3, 1..8)) {
        let mut formats = Vec::new();
        for pick in order {
            let wanted = custom_of(4_u32.saturating_add(pick.saturating_mul(4)));
            let at = intern(&mut formats, wanted);
            prop_assert_eq!(formats.get(at), Some(&wanted));
            prop_assert_eq!(intern(&mut formats, wanted), at);
        }
    }
}
