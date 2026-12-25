//! XInput 1.4 (xinput1_4.dll) の関数と、XInput の三つの版が共に使う状態と決まり。
//!
//! 1.3 ([`super::xinput1_3`]) と 9.1.0 ([`super::xinput9_1_0`]) の関数も、ここの状態と、つないだコントローラが無いときの決まり
//! ([`pads`]) を使う。返す値は Windows 実機の出力 (guest/xinput.golden・guest/xinputoff.golden) で確かめる。

use sake_save::Save;

pub mod api;
pub(crate) mod pads;


/// XInput の三つの版の状態。止めるのは版 (DLL) ごと。
#[derive(Debug, Default, Save)]
pub struct Xinput {
    /// xinput1_3.dll の `XInputEnable`。
    #[save(1)]
    pub(crate) v1_3: pads::Reports,
    /// xinput1_4.dll の `XInputEnable`。
    #[save(2)]
    pub(crate) v1_4: pads::Reports,
}

sake::win::leaf::leaf!(Xinput1_4, Xinput);

/// この DLL の関数の表。src/xinput1_4/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Xinput {}
