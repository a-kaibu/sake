//! DirectInput: dinput8.dll の `DirectInput8Create` と、IDirectInput8・IDirectInputDevice8 の方法。dinput.dll の
//! ([`super::dinput`]) IDirectInput・IDirectInputDevice も、同じ状態と方法を使う。
//!
//! 装置の状態 ([`device`]) とオブジェクトの数え方 ([`object`]) は版に依らない。返す値は Windows 実機の出力
//! (guest/dinput8.golden・guest/dinputfg.golden) で確かめる。

pub mod api;
pub mod cases;
pub(crate) mod create;
pub(crate) mod device;
pub(crate) mod ids;
mod keyboard;
pub(crate) mod layout;
mod mouse;
mod needs;
pub(crate) mod object;
#[cfg(kani)]
mod proofs;
pub mod vtables;

use sake::win::user32::desk::Desk;
use sake_save::Save;
use sake::win::ole32::shared::SharedObjects;

/// dinput8.dll と dinput.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Dinput8 {
    /// IDirectInput8 と装置。
    #[save(1)]
    pub(crate) objects: SharedObjects<object::Face, object::Kind>,
    /// dinput8.dll のどれかの装置を取得したことがあるか。
    #[save(2)]
    pub(crate) acquired: bool,
}

sake::win::leaf::leaf!(Dinput8, Dinput8, over Desk, interfaces &vtables::INTERFACES);

/// この DLL の関数の表。src/dinput8/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dinput8 {}
