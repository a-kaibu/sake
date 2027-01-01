use proptest::prelude::*;

use super::{AppData, Slot, UNSET};
use crate::object::{Edition, Face, Kind, Objects};

/// 値は装置と位置ごとで、忘れるのはその装置の分だけ。
#[test]
fn values_belong_to_one_device() {
    let mut objects = Objects::default();
    objects.insert(Face::Ansi, 0x100, Kind::Input(Edition::Eight));
    objects.insert(Face::Ansi, 0x200, Kind::Input(Edition::Eight));
    let [one, other] = [0x100, 0x200].map(|addr| objects.identity(addr).unwrap());
    let mut table = AppData::default();
    let slots = [Slot { device: one, offset: 0 }, Slot { device: one, offset: 4 }, Slot { device: other, offset: 0 }];
    for (slot, value) in slots.into_iter().zip([1, 2, 3]) {
        table.set(slot, value);
    }
    assert_eq!(slots.map(|slot| table.get(slot)), [1, 2, 3]);
    table.forget(one);
    assert_eq!(slots.map(|slot| table.get(slot)), [UNSET, UNSET, 3]);
}

proptest! {
    /// 装置の値を忘れると、どの位置も据えていない値になる。
    #[test]
    fn a_forgotten_device_has_no_values(offsets in proptest::collection::vec(0_u32..64, 1..6), value: u32) {
        let mut objects = Objects::default();
        objects.insert(Face::Ansi, 0x100, Kind::Input(Edition::Eight));
        let device = objects.identity(0x100).unwrap();
        let mut table = AppData::default();
        for offset in &offsets {
            table.set(Slot { device, offset: *offset }, value.into());
        }
        table.forget(device);
        for offset in offsets {
            prop_assert_eq!(table.get(Slot { device, offset }), UNSET);
        }
    }
}
