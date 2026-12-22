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

use crate::win::ctx::DllState;
use crate::win::ole32::shared::SharedObjects;
use crate::win::{Core, Windows};

/// dinput8.dll と dinput.dll の状態。
#[derive(Debug, Default)]
pub struct Dinput8 {
    /// IDirectInput8 と装置。
    pub(in crate::win) objects: SharedObjects<object::Face, object::Kind>,
    /// dinput8.dll のどれかの装置を取得したことがあるか。
    pub(crate) acquired: bool,
}

impl DllState for Dinput8 {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.dinput8, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.dinput8
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Dinput8`] の [`crate::win::api::Dll::tables`])。win/dinput8/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for Dinput8 {}
