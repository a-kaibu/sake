//! 音の圧縮の変換の流れ: 開く・大きさを聞く・頭を用意する・変換する・閉じること。
//!
//! 決まりは Windows 実機 (guest/acmstream.golden) で測った。流れの関数は最後のエラーを変えない。駆動部を探す acmStreamOpen と
//! acmFormatSuggest は、引数を確かめた後で最後のエラーを 0 にする。

mod opening;
use self::opening::acm_stream_open;
pub(super) use self::opening::{converts, open_built_in};
pub(super) use sake_msacm32_core::drivers::OpenArgs;
pub(super) use sake_msacm32_core::state::Stream;
use sake_msacm32_core::calls;
use sake_msacm32_core::streams::{self, headers};
use sake::win::api::{Api, api};

/// 流れの関数。
pub static APIS: [Api; 7] = [
    api!(Msacm32, "acmStreamClose", narrow step(super::view::streams) streams::Close),
    api!(Msacm32, "acmStreamConvert", narrow step(super::view::streams) headers::Convert),
    api!(Msacm32, "acmStreamOpen", acm_stream_open, loads Unmeasured),
    api!(Msacm32, "acmStreamPrepareHeader", narrow step(super::view::streams) headers::Prepare),
    api!(Msacm32, "acmStreamReset", narrow pure(super::view::handles) calls::stream_reset),
    api!(Msacm32, "acmStreamSize", narrow step(super::view::streams) streams::Size),
    api!(Msacm32, "acmStreamUnprepareHeader", narrow step(super::view::streams) headers::Unprepare),
];

/// ACM_STREAMOPENF_QUERY・ACM_STREAMOPENF_ASYNC・ACM_STREAMOPENF_NONREALTIME。
pub(super) const OPEN_QUERY: u32 = 1;
pub(super) const OPEN_ASYNC: u32 = 2;
const OPEN_NONREALTIME: u32 = 4;
/// CALLBACK_TYPEMASK。
const CALLBACKS: u32 = 0x0007_0000;
/// WAVEFILTER のバイト数。
const FILTER: u32 = 32;
