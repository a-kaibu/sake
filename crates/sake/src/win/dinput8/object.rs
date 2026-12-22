//! DirectInput のオブジェクトの種類と面。参照の数は [`SharedObjects`] が数える。
//!
//! Windows 実機 (guest/dinput8.golden の *.query.*): 同じインターフェイスの照会は同じポインタ、A と W と IUnknown は互いに
//! 別のポインタを返し、参照の数はどのポインタからも同じ一つを数える。

use super::device::Device;
use crate::win::user32::Travel;
use crate::win::ole32::shared::SharedObjects;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Face {
    /// A のインターフェイス。
    Ansi,
    /// W のインターフェイス。
    Wide,
    /// IUnknown。
    Unknown,
}

/// インターフェイスの世代。世代ごとに DLL も IID も仮想関数の表も違い、装置の規則は同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edition {
    /// dinput.dll の IDirectInput・IDirectInput2・IDirectInput7 とその装置。
    Classic,
    /// dinput8.dll の IDirectInput8 とその装置。
    Eight,
}

/// 装置の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gear {
    /// システムのキーボード。
    Keyboard,
    /// システムのマウス。最後に状態を読んだ (読んでいなければ取得した) ときまでの動きの合計。
    Mouse(Travel),
}

/// オブジェクトの種類と状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// IDirectInput。
    Input(Edition),
    /// 装置の IDirectInputDevice。
    Device(Edition, Gear, Device),
}

impl Kind {
    /// 装置の種類。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ `None`
    /// - 後: 装置の種類
    pub(crate) const fn gear(self) -> Option<Gear> {
        match self {
            Kind::Device(_, gear, _) => Some(gear),
            Kind::Input(_) => None,
        }
    }

    /// 世代。
    ///
    /// # 契約
    /// - 後: 作った DLL の世代
    pub(crate) const fn edition(self) -> Edition {
        match self {
            Kind::Device(edition, _, _) | Kind::Input(edition) => edition,
        }
    }
}

impl SharedObjects<Face, Kind> {
    /// ポインタ `addr` の装置の状態。
    ///
    /// # 契約
    /// - 拒む: 装置のポインタでなければ `None`
    /// - 後: 装置の状態を書き換えられる形で貸す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Device>)]
    pub(crate) fn device(&mut self, addr: u32) -> Option<&mut Device> {
        match self.kind_mut(addr)? {
            Kind::Device(_, _, device) => Some(device),
            Kind::Input(_) => None,
        }
    }

    /// ポインタ `addr` のマウスの、読んだ動きの合計を `travel` にする。
    ///
    /// # 契約
    /// - 後: `addr` がマウスなら、以後の動きは `travel` からの差。他は何も変えない @test(only_a_mouse_remembers_its_travel)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Travel))]
    pub(crate) fn read_to(&mut self, addr: u32, travel: Travel) {
        let Some(kind) = self.kind_mut(addr) else { return };
        if let Kind::Device(edition, Gear::Mouse(_), device) = *kind {
            *kind = Kind::Device(edition, Gear::Mouse(travel), device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Edition, Face, Gear, Kind, SharedObjects};
    use crate::win::dinput8::device::Device;
    use crate::win::user32::Travel;

    /// 読んだ動きの合計を覚えるのはマウスだけ。
    #[test]
    fn only_a_mouse_remembers_its_travel() {
        let mut objects = SharedObjects::default();
        let mouse = Kind::Device(Edition::Classic, Gear::Mouse(Travel::default()), Device::NEW);
        objects.insert(Face::Ansi, 0x100, Kind::Input(Edition::Eight));
        objects.insert(Face::Ansi, 0x200, mouse);
        objects.insert(Face::Ansi, 0x300, Kind::Device(Edition::Classic, Gear::Keyboard, Device::NEW));
        let travel = Travel { x: 3, y: -2, wheel: 120 };
        for addr in [0x100, 0x200, 0x300, 0x400] {
            objects.read_to(addr, travel);
        }
        assert_eq!(objects.kind(0x200).and_then(Kind::gear), Some(Gear::Mouse(travel)));
        assert_eq!(objects.kind(0x300).and_then(Kind::gear), Some(Gear::Keyboard));
        assert_eq!(objects.kind(0x100), Some(Kind::Input(Edition::Eight)));
        assert!(objects.device(0x200).is_some() && objects.device(0x100).is_none());
    }
}
