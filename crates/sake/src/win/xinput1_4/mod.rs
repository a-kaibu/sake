//! XInput 1.4 (xinput1_4.dll) の関数と、XInput の三つの版が共に使う状態と決まり。
//!
//! 1.3 ([`super::xinput1_3`]) と 9.1.0 ([`super::xinput9_1_0`]) の関数も、ここの状態と、つないだコントローラが無いときの決まり
//! ([`pads`]) を使う。返す値は Windows 実機の出力 (guest/xinput.golden・guest/xinputoff.golden) で確かめる。

pub mod api;
pub(in crate::win) mod pads;

use crate::win::ctx::DllState;
use crate::win::{Core, Windows};

/// XInput の三つの版の状態。止めるのは版 (DLL) ごと。
#[derive(Debug, Default)]
pub struct Xinput {
    /// xinput1_3.dll の `XInputEnable`。
    pub(in crate::win) v1_3: pads::Reports,
    /// xinput1_4.dll の `XInputEnable`。
    pub(in crate::win) v1_4: pads::Reports,
}

impl DllState for Xinput {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.xinput1_4, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.xinput1_4
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Xinput1_4`] の [`crate::win::api::Dll::tables`])。win/xinput1_4/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for Xinput {}
