//! 音の圧縮の変換の流れ: 開く・大きさを聞く・頭を用意する・変換する・閉じること。
//!
//! 決まりは Windows 実機 (guest/acmstream.golden) で測った。流れの関数は最後のエラーを変えない。駆動部を探す acmStreamOpen と
//! acmFormatSuggest は、引数を確かめた後で最後のエラーを 0 にする。

use sake_msacm32_core::calls;
use sake_msacm32_core::{beginning, streams::{self, headers}};
use sake::win::api::{Api, api};

/// 流れの関数。
pub static APIS: [Api; 7] = [
    api!(Msacm32, "acmStreamClose", narrow step(super::view::driven) streams::Close),
    api!(Msacm32, "acmStreamConvert", narrow step(super::view::driven) headers::Convert),
    api!(Msacm32, "acmStreamOpen", narrow step(super::view::driven) beginning::Open, loads Unmeasured),
    api!(Msacm32, "acmStreamPrepareHeader", narrow step(super::view::driven) headers::Prepare),
    api!(Msacm32, "acmStreamReset", narrow pure(super::view::handles) calls::stream_reset),
    api!(Msacm32, "acmStreamSize", narrow step(super::view::driven) streams::Size),
    api!(Msacm32, "acmStreamUnprepareHeader", narrow step(super::view::driven) headers::Unprepare),
];
