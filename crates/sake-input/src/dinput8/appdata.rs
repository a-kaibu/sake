//! DIPROP_APPDATA: 装置のオブジェクトごとの応用の値。GetDeviceData の uAppData に出る。
//!
//! Windows 実機の値は guest/dinputproperty.golden の appdata の場面。

use sake::win::ole32::shared::BodyId;
use sake_ordered::BTreeMap;
use sake_save::Save;

/// 据えていないオブジェクトの値。
const UNSET: u32 = u32::MAX;

/// オブジェクトを指す: 装置と、据えた形式の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) struct Slot {
    /// 装置。
    #[save(1)]
    pub(crate) device: BodyId,
    /// 据えた形式の中の位置 (dwOfs)。
    #[save(2)]
    pub(crate) offset: u32,
}

/// 据えた応用の値の表。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub(crate) struct AppData(BTreeMap<Slot, u32>);

impl AppData {
    /// `slot` の値 (据えていなければ -1)。
    pub(crate) fn get(&self, slot: Slot) -> u32 {
        match self.0.get(&slot) {
            Some(value) => *value,
            None => UNSET,
        }
    }

    /// `slot` に `value` を据える。
    pub(crate) fn set(&mut self, slot: Slot, value: u32) {
        self.0.insert(slot, value);
    }

    /// 装置 `device` の値を全て忘れる (SetDataFormat と解放)。
    pub(crate) fn forget(&mut self, device: BodyId) {
        self.0.retain(|slot, _| slot.device != device);
    }
}

#[cfg(test)]
mod tests {
    use super::{AppData, Slot, UNSET};
    use crate::dinput8::Dinput8;
    use crate::dinput8::object::{Edition, Face, Kind};

    /// 値は装置と位置ごとで、忘れるのはその装置の分だけ。
    #[test]
    fn values_belong_to_one_device() {
        let mut state = Dinput8::default();
        state.objects.insert(Face::Ansi, 0x100, Kind::Input(Edition::Eight));
        state.objects.insert(Face::Ansi, 0x200, Kind::Input(Edition::Eight));
        let [one, other] = [0x100, 0x200].map(|addr| state.objects.identity(addr).unwrap());
        let mut table = AppData::default();
        let slots = [Slot { device: one, offset: 0 }, Slot { device: one, offset: 4 }, Slot { device: other, offset: 0 }];
        for (slot, value) in slots.into_iter().zip([1, 2, 3]) {
            table.set(slot, value);
        }
        assert_eq!(slots.map(|slot| table.get(slot)), [1, 2, 3]);
        table.forget(one);
        assert_eq!(slots.map(|slot| table.get(slot)), [UNSET, UNSET, 3]);
    }
}
