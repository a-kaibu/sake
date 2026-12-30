//! XInput 1.4 (xinput1_4.dll) の関数と、XInput の三つの版が共に使う状態と決まり。
//!
//! 1.3 ([`super::xinput1_3`]) と 9.1.0 ([`super::xinput9_1_0`]) の表もここの状態を借りる。処理は [`sake_xinput_core`]。返す値は Windows 実機の出力 (guest/xinput.golden・guest/xinputoff.golden) で確かめる。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_save::Save;
use sake_xinput_core::pads::{Pads, Switches, Version};

pub mod api;

/// XInput の三つの版の状態。
#[derive(Debug, Default, Save)]
pub struct Xinput {
    /// 版ごとの知らせの指定。
    switches: Switches,
}

sake::win::leaf::leaf!(Xinput1_4, Xinput);

/// 版 `version` の関数の借りる状態。
pub(crate) fn pads<'a>(ctx: &'a mut Ctx<'_, '_, Xinput>, version: Version) -> Pads<'a> {
    let process = ctx.process();
    let (xinput, _, _, env) = ctx.layers();
    Pads { switches: &mut xinput.switches, version, guest: Guest::new(env, process) }
}

/// この DLL の関数の表。src/xinput1_4/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Xinput {}
