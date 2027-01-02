//! 試しで求めた設定があるか。
//!
//! dmFields に無い縦横は今の設定、無い深さと周波数はどれでもよい。24 ビットは 32 ビットの設定を指す。Windows は dmSize の分だけ
//! DEVMODEA を読む: dmFields まで届かなければ何も求めないので成功、届いて縦横の全てに届かなければ求めた縦横が 0 になって
//! DISP_CHANGE_BADMODE。周波数の 1 (装置の既定) は今の周波数と同じ。

#[cfg(kani)]
mod proofs;

use crate::cases::User32Case;
use crate::screenmode::{DEPTHS, FREQUENCY, SIZES};

/// 答えに使う dmFields の旗: dmBitsPerPel。
const FIELD_BITS: u32 = 0x0004_0000;
/// dmFields の旗: dmBitsPerPel・dmPelsWidth・dmPelsHeight・dmDisplayFlags・dmDisplayFrequency。
const FIELD_WIDTH: u32 = 0x0008_0000;
const FIELD_HEIGHT: u32 = 0x0010_0000;
const FIELD_FLAGS: u32 = 0x0020_0000;
const FIELD_FREQUENCY: u32 = 0x0040_0000;
const FIELD_PLACE: u32 = FIELD_WIDTH | FIELD_HEIGHT;
/// 画面の答えに効かないと測った旗: プリンタの DM_ORIENTATION と、意味の無い最上位のビット。
const FIELDS_IDLE: u32 = 0x8000_0001;
const FIELDS_KNOWN: u32 = FIELDS_IDLE | FIELD_BITS | FIELD_PLACE | FIELD_FLAGS | FIELD_FREQUENCY;
/// dmDisplayFrequency の装置の既定。
const DEFAULT_FREQUENCY: u32 = 1;
/// dmFields に届かない dmSize の最大と、全ての欄に届く dmSize の最小と、測った最大。
const SIZE_WITHOUT_FIELDS: u32 = 0x26;
pub(super) const SIZE_WHOLE: u32 = 0x7C;
const SIZE_MOST: u32 = 0xF000;

/// DEVMODEA から読む欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// dmSize。
    pub size: u32,
    /// dmFields。
    pub fields: u32,
    /// dmBitsPerPel。
    pub bits: u32,
    /// dmPelsWidth と dmPelsHeight。
    pub place: sake_geom::Point<u32>,
    /// dmDisplayFlags。
    pub flags: u32,
    /// dmDisplayFrequency。
    pub frequency: u32,
}

/// 今の画面の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now(pub (u32, u32));

/// 今の画面が `now` の大きさのとき、求めた設定があるか。
///
/// # 契約
/// - 拒む: 測った最大より大きい dmSize、欄の途中までの dmSize で縦横の両方を求めないもの、測っていない dmFields の旗、0 でない dmDisplayFlags なら、その場合 @kani(user_display_asked)
/// - 後: dmFields に届かない dmSize なら真。欄の途中までの dmSize なら偽。それ以外は、求めた欄の全てに合う設定が番号の順の設定にあるか @kani(user_display_asked) @test(sake::guests cdstest::the_default_host_matches_windows) @test(switching_keeps_the_rules)
pub fn available(asked: Asked, now: Now) -> Result<bool, User32Case> {
    let has = |field: u32| asked.fields & field != 0;
    if asked.size <= SIZE_WITHOUT_FIELDS {
        return Ok(true);
    }
    if asked.size > SIZE_MOST {
        return Err(User32Case::DevModeOverMeasured);
    }
    if asked.size < SIZE_WHOLE {
        return if asked.fields & FIELD_PLACE == FIELD_PLACE { Ok(false) } else { Err(User32Case::DevModeCutShort) };
    }
    if asked.fields & !FIELDS_KNOWN != 0 || (has(FIELD_FLAGS) && asked.flags != 0) {
        return Err(User32Case::OtherDevModeFields);
    }
    let width = if has(FIELD_WIDTH) { asked.place.x } else { now.0.0 };
    let height = if has(FIELD_HEIGHT) { asked.place.y } else { now.0.1 };
    let depth = if asked.bits == 24 { 32 } else { asked.bits };
    let deep = !has(FIELD_BITS) || DEPTHS.contains(&depth);
    let refreshed = !has(FIELD_FREQUENCY) || matches!(asked.frequency, DEFAULT_FREQUENCY | FREQUENCY);
    Ok(deep && refreshed && SIZES.contains(&(width, height)))
}
