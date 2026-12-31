//! DirectInput のオブジェクトの種類と面。参照の数は [`SharedObjects`] が数える。
//!
//! Windows 実機 (guest/dinput8.golden の *.query.*): 同じインターフェイスの照会は同じポインタ、A と W と IUnknown は互いに
//! 別のポインタを返し、参照の数はどのポインタからも同じ一つを数える。

use sake_save::Save;
use crate::device::Device;
use sake_user32_core::pointer::Travel;
use sake_input_core::dinput::custom::Custom;
use sake_ole32_core::shared::SharedObjects;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// A のインターフェイス。
    Ansi,
    /// W のインターフェイス。
    Wide,
    /// IUnknown。
    Unknown,
}

/// インターフェイスの世代。世代ごとに DLL も IID も仮想関数の表も違い、装置の規則は同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Edition {
    /// dinput.dll の IDirectInput・IDirectInput2・IDirectInput7 とその装置。
    Classic,
    /// dinput8.dll の IDirectInput8 とその装置。
    Eight,
}

/// 装置の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Gear {
    /// システムのキーボード。
    Keyboard,
    /// システムのマウス。最後に状態を読んだ (読んでいなければ取得した) ときまでの動きの合計。
    Mouse(Travel),
}

/// オブジェクトの種類と状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// IDirectInput。
    Input(Edition),
    /// 装置の IDirectInputDevice。
    Device(Edition, Gear, Device),
}

impl Kind {
    /// 装置の種類。
    #[must_use]
    pub const fn gear(self) -> Option<Gear> {
        match self {
            Kind::Device(_, gear, _) => Some(gear),
            Kind::Input(_) => None,
        }
    }

    /// 世代。
    #[must_use]
    pub const fn edition(self) -> Edition {
        match self {
            Kind::Device(edition, _, _) | Kind::Input(edition) => edition,
        }
    }
}

/// DirectInput のオブジェクトの表。
pub type Objects = SharedObjects<Face, Kind>;

/// ポインタ `addr` の装置の状態。
#[flux_rs::spec(fn(&mut Objects, u32) -> Option<&mut Device>)]
#[must_use]
pub fn device(objects: &mut Objects, addr: u32) -> Option<&mut Device> {
    match objects.kind_mut(addr)? {
        Kind::Device(_, _, device) => Some(device),
        Kind::Input(_) => None,
    }
}

/// ポインタ `addr` のマウスの動きの起点を `travel` にする (取得したとき。それまでの動きは数えない)。
///
/// # 契約
/// - 後: `addr` がマウスなら、以後の動きは `travel` からの差。他は何も変えない @test(only_a_mouse_remembers_its_travel)
pub fn mark_at(objects: &mut Objects, addr: u32, travel: Travel) {
    let Some(kind) = objects.kind_mut(addr) else { return };
    if let Kind::Device(edition, Gear::Mouse(_), device) = *kind {
        *kind = Kind::Device(edition, Gear::Mouse(travel), device);
    }
}

/// 取得している間にポインタ `addr` のマウスを `travel` まで読む。起点からの動きと、取得していた間の合計を返す。
///
/// # 契約
/// - 後: `addr` がマウスなら起点を `travel` にして、差を合計に足す。他は `None` @test(only_a_mouse_remembers_its_travel)
#[must_use]
pub fn read_to(objects: &mut Objects, addr: u32, travel: Travel) -> Option<(Travel, Travel)> {
    let kind = objects.kind_mut(addr)?;
    let Kind::Device(edition, Gear::Mouse(mark), mut device) = *kind else { return None };
    let moved = travel.since(mark);
    let total = device.carry(moved);
    *kind = Kind::Device(edition, Gear::Mouse(travel), device);
    Some((moved, total))
}

/// 自作の形式 `custom` を表 `formats` に置いて、その番号を返す。同じ形式は同じ番号。
///
/// # 契約
/// - 後: 番号で引くと `custom` @test(equal_formats_share_a_number)
#[must_use]
pub fn intern(formats: &mut Vec<Custom>, custom: Custom) -> usize {
    if let Some(at) = formats.iter().position(|known| *known == custom) {
        return at;
    }
    formats.push(custom);
    formats.len().saturating_sub(1)
}

#[cfg(test)]
mod tests;
