//! DirectInput: dinput8.dll の `DirectInput8Create` と、IDirectInput8・IDirectInputDevice8 の方法。dinput.dll の
//! ([`super::dinput`]) IDirectInput・IDirectInputDevice も、同じ状態と方法を使う。
//!
//! 装置の状態 ([`device`]) とオブジェクトの数え方 ([`object`]) は版に依らない。返す値は Windows 実機の出力
//! (guest/dinput8.golden・guest/dinputfg.golden) で確かめる。

pub mod api;
pub mod cases;
pub(crate) mod enumerate;
pub(crate) mod force;
mod needs;
pub mod vtables;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake::win::ole32::shared::SharedObjects;
use sake_dinput_core::{appdata, object};
use sake_dinput_core::device::Device;
use sake_user32::Travel;

/// dinput8.dll と dinput.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Dinput8 {
    /// IDirectInput8 と装置。
    pub(crate) objects: SharedObjects<object::Face, object::Kind>,
    /// dinput8.dll のどれかの装置を取得したことがあるか。
    pub(crate) acquired: bool,
    /// 据えた自作のデータの形式の表 ([`sake_input_core::dinput::layout::Layout::Custom`] の番号で引く)。
    pub(crate) formats: Vec<sake_input_core::dinput::custom::Custom>,
    /// DIPROP_APPDATA で据えた値。
    pub(crate) app: appdata::AppData,
}

impl Dinput8 {
    /// ポインタ `addr` の装置の状態。
    pub(crate) fn device(&mut self, addr: u32) -> Option<&mut Device> {
        object::device(&mut self.objects, addr)
    }

    /// ポインタ `addr` のマウスの動きの起点を `travel` にする ([`object::mark_at`])。
    pub(crate) fn mark_at(&mut self, addr: u32, travel: Travel) {
        object::mark_at(&mut self.objects, addr, travel);
    }

    /// ポインタ `addr` のマウスを `travel` まで読む ([`object::read_to`])。
    pub(crate) fn read_to(&mut self, addr: u32, travel: Travel) -> Option<(Travel, Travel)> {
        object::read_to(&mut self.objects, addr, travel)
    }

    /// 自作の形式の表に置く ([`object::intern`])。
    pub(crate) fn intern(&mut self, custom: sake_input_core::dinput::custom::Custom) -> usize {
        object::intern(&mut self.formats, custom)
    }
}

sake::win::leaf::leaf!(Dinput8, Dinput8, over Desk, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。src/dinput8/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dinput8 {}
