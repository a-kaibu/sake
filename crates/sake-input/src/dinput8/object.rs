//! DirectInput のオブジェクトの種類と面。参照の数は [`sake::win::ole32::shared::SharedObjects`] が数える。
//!
//! Windows 実機 (guest/dinput8.golden の *.query.*): 同じインターフェイスの照会は同じポインタ、A と W と IUnknown は互いに
//! 別のポインタを返し、参照の数はどのポインタからも同じ一つを数える。

use sake_save::Save;
use super::Dinput8;
use super::device::Device;
use sake_user32::Travel;
use sake_input_core::dinput::custom::Custom;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) enum Face {
    /// A のインターフェイス。
    #[save(1)]
    Ansi,
    /// W のインターフェイス。
    #[save(2)]
    Wide,
    /// IUnknown。
    #[save(3)]
    Unknown,
}

/// インターフェイスの世代。世代ごとに DLL も IID も仮想関数の表も違い、装置の規則は同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Edition {
    /// dinput.dll の IDirectInput・IDirectInput2・IDirectInput7 とその装置。
    #[save(1)]
    Classic,
    /// dinput8.dll の IDirectInput8 とその装置。
    #[save(2)]
    Eight,
}

/// 装置の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Gear {
    /// システムのキーボード。
    #[save(1)]
    Keyboard,
    /// システムのマウス。最後に状態を読んだ (読んでいなければ取得した) ときまでの動きの合計。
    #[save(2)]
    Mouse(#[save(1)] Travel),
}

/// オブジェクトの種類と状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Kind {
    /// IDirectInput。
    #[save(1)]
    Input(#[save(1)] Edition),
    /// 装置の IDirectInputDevice。
    #[save(2)]
    Device(#[save(1)] Edition, #[save(2)] Gear, #[save(3)] Device),
}

impl Kind {
    /// 装置の種類。
    pub(crate) const fn gear(self) -> Option<Gear> {
        match self {
            Kind::Device(_, gear, _) => Some(gear),
            Kind::Input(_) => None,
        }
    }

    /// 世代。
    pub(crate) const fn edition(self) -> Edition {
        match self {
            Kind::Device(edition, _, _) | Kind::Input(edition) => edition,
        }
    }
}

impl Dinput8 {
    /// ポインタ `addr` の装置の状態。
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Device>)]
    pub(crate) fn device(&mut self, addr: u32) -> Option<&mut Device> {
        match self.objects.kind_mut(addr)? {
            Kind::Device(_, _, device) => Some(device),
            Kind::Input(_) => None,
        }
    }

    /// ポインタ `addr` のマウスの動きの起点を `travel` にする (取得したとき。それまでの動きは数えない)。
    ///
    /// # 契約
    /// - 後: `addr` がマウスなら、以後の動きは `travel` からの差。他は何も変えない @test(only_a_mouse_remembers_its_travel)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Travel))]
    pub(crate) fn mark_at(&mut self, addr: u32, travel: Travel) {
        let Some(kind) = self.objects.kind_mut(addr) else { return };
        if let Kind::Device(edition, Gear::Mouse(_), device) = *kind {
            *kind = Kind::Device(edition, Gear::Mouse(travel), device);
        }
    }

    /// 取得している間にポインタ `addr` のマウスを `travel` まで読む。起点からの動きと、取得していた間の合計を返す。
    ///
    /// # 契約
    /// - 後: `addr` がマウスなら起点を `travel` にして、差を合計に足す。他は `None` @test(only_a_mouse_remembers_its_travel)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Travel) -> Option<(Travel, Travel)>)]
    pub(crate) fn read_to(&mut self, addr: u32, travel: Travel) -> Option<(Travel, Travel)> {
        let kind = self.objects.kind_mut(addr)?;
        let Kind::Device(edition, Gear::Mouse(mark), mut device) = *kind else { return None };
        let moved = travel.since(mark);
        let total = device.carry(moved);
        *kind = Kind::Device(edition, Gear::Mouse(travel), device);
        Some((moved, total))
    }

    /// 自作の形式 `custom` を表に置いて、その番号を返す。同じ形式は同じ番号。
    ///
    /// # 契約
    /// - 後: 番号で引くと `custom` @test(equal_formats_share_a_number)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 形式はどれでも (比べて置くだけ)
    pub(crate) fn intern(&mut self, custom: Custom) -> usize {
        if let Some(at) = self.formats.iter().position(|known| *known == custom) {
            return at;
        }
        self.formats.push(custom);
        self.formats.len().saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Edition, Face, Gear, Kind};
    use crate::dinput8::{Dinput8, device::Device};
    use sake_user32::Travel;
    use sake_input_core::dinput::custom::{self, Assignment};

    /// 読んだ動きの合計を覚えるのはマウスだけ。
    #[test]
    fn only_a_mouse_remembers_its_travel() {
        let mut state = Dinput8::default();
        let mouse = Kind::Device(Edition::Classic, Gear::Mouse(Travel::default()), Device::NEW);
        state.objects.insert(Face::Ansi, 0x100, Kind::Input(Edition::Eight));
        state.objects.insert(Face::Ansi, 0x200, mouse);
        state.objects.insert(Face::Ansi, 0x300, Kind::Device(Edition::Classic, Gear::Keyboard, Device::NEW));
        let travel = Travel { x: 3, y: -2, wheel: 120 };
        for addr in [0x100, 0x200, 0x300, 0x400] {
            state.mark_at(addr, travel);
        }
        let further = Travel { x: 4, y: 0, wheel: 120 };
        assert_eq!(state.read_to(0x200, further), Some((Travel { x: 1, y: 2, wheel: 0 }, Travel { x: 1, y: 2, wheel: 0 })));
        assert_eq!(state.read_to(0x300, further), None);
        state.mark_at(0x200, travel);
        assert_eq!(state.objects.kind(0x200).and_then(Kind::gear), Some(Gear::Mouse(travel)));
        assert_eq!(state.objects.kind(0x300).and_then(Kind::gear), Some(Gear::Keyboard));
        assert_eq!(state.objects.kind(0x100), Some(Kind::Input(Edition::Eight)));
        assert!(state.device(0x200).is_some() && state.device(0x100).is_none());
    }

    /// 表の形式は、同じものが同じ番号になる。
    #[test]
    fn equal_formats_share_a_number() {
        let mut state = Dinput8::default();
        let [one, other] = [4, 8].map(|size| Assignment::new(custom::Kind::Mouse, 2, size).map(Assignment::finish).unwrap());
        assert_eq!([state.intern(one), state.intern(other), state.intern(one)], [0, 1, 0]);
        assert_eq!(state.formats, [one, other]);
    }
}
