//! 音の圧縮の駆動部の関数の表。処理は `sake_msacm32_core` にある。
//!
//! 駆動部は Windows に初めから入っている六つで、説明と形式は Windows 実機 (guest/dxsound.golden) の記録から build/acm.rs が作る表。
//! 実機の最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・
//! 閉じる度に 0 にする。列挙が終わると 0 になる。

use sake_msacm32_core::calls as calls_core;
use sake_msacm32_core::metrics::asking::Metrics;
use sake_msacm32_core::{adding, describing, listing, opening, suggest};
use sake::win::api::{Api, api};

/// 駆動部を答える関数。
pub static APIS: [Api; 14] = [
    api!(Msacm32, "acmDriverAddA", narrow step(super::view::driven) adding::AddA, loads Unmeasured),
    api!(Msacm32, "acmDriverAddW", narrow step(super::view::driven) adding::AddW, loads Unmeasured),
    api!(Msacm32, "acmDriverClose", narrow step(super::view::driven) opening::Close),
    api!(Msacm32, "acmDriverDetailsA", narrow step(super::view::described) describing::DetailsA, loads Unmeasured),
    api!(Msacm32, "acmDriverDetailsW", narrow step(super::view::described) describing::DetailsW, loads Unmeasured),
    api!(Msacm32, "acmDriverEnum", narrow step(super::view::driven) listing::Enum),
    api!(Msacm32, "acmDriverID", narrow pure(super::view::naming) calls_core::driver_id),
    api!(Msacm32, "acmDriverOpen", narrow step(super::view::driven) opening::Open, loads Unmeasured),
    api!(Msacm32, "acmDriverRemove", narrow step(super::view::driven) adding::Remove),
    api!(Msacm32, "acmFormatTagDetailsA", narrow step(super::view::described) describing::TagA, loads Unmeasured),
    api!(Msacm32, "acmFormatTagDetailsW", narrow step(super::view::described) describing::TagW, loads Unmeasured),
    api!(Msacm32, "acmFormatSuggest", narrow step(super::view::driven) suggest::Suggest, loads Unmeasured),
    api!(Msacm32, "acmGetVersion", narrow pure(super::view::handles) calls_core::get_version),
    api!(Msacm32, "acmMetrics", narrow step(super::view::driven) Metrics),
];
