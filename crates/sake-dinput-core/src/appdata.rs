//! DIPROP_APPDATA: 装置のオブジェクトごとの応用の値。GetDeviceData の uAppData に出る。
//!
//! Windows 実機の値は guest/dinputproperty.golden の appdata の場面。

use sake_ole32_core::shared::BodyId;
use sake_ordered::BTreeMap;
use sake_save::Save;

/// 据えていないオブジェクトの値。
const UNSET: u64 = u64::MAX;

/// オブジェクトを指す: 装置と、据えた形式の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Slot {
    /// 装置。
    pub device: BodyId,
    /// 据えた形式の中の位置 (dwOfs)。
    pub offset: u32,
}

/// 据えた応用の値の表。
#[derive(Debug, Default, Save)]
pub struct AppData(BTreeMap<Slot, u64>);

impl AppData {
    /// `slot` の値 (据えていなければ -1)。32 ビットのプログラムは下の 4 バイトを読む。
    #[must_use]
    pub fn get(&self, slot: Slot) -> u64 {
        match self.0.get(&slot) {
            Some(value) => *value,
            None => UNSET,
        }
    }

    /// `slot` に `value` を据える。
    pub fn set(&mut self, slot: Slot, value: u64) {
        self.0.insert(slot, value);
    }

    /// 装置 `device` の値を全て忘れる (SetDataFormat と解放)。
    pub fn forget(&mut self, device: BodyId) {
        self.0.retain(|slot, _| slot.device != device);
    }
}

#[cfg(test)]
mod tests;
