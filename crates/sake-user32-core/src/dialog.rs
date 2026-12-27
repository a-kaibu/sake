//! ダイアログの単位と書体の高さの換え方。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Ratio, mul_div};
use std::ops::Range;

/// 画面の縦の論理の点の数 (LOGPIXELSY)。
const LOGPIXELSY: i32 = 96;

/// ダイアログの単位で書いた位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Units {
    /// 左。
    pub x: i32,
    /// 上。
    pub y: i32,
    /// 幅。
    pub cx: i32,
    /// 高さ。
    pub cy: i32,
}

/// ダイアログの基準の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Base {
    /// 横。
    pub across: i32,
    /// 縦。
    pub down: i32,
}

/// ダイアログの単位 (x, y, cx, cy) を基準の単位 `units` で画素にする (各々を MulDiv。横は 4、縦は 8 で割る)。
///
/// # 契約
/// - 後: x と cx は MulDiv(値, 横, 4)、y と cy は MulDiv(値, 縦, 8) (Windows 実機 guest/dialog.golden の map と子の rect) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_units_to_pixels)
#[must_use]
pub fn to_pixels(Units { x, y, cx, cy }: Units, Base { across, down }: Base) -> [i32; 4] {
    let (across, down) = (Ratio { num: across, den: 4 }, Ratio { num: down, den: 8 });
    [mul_div(x, across), mul_div(y, down), mul_div(cx, across), mul_div(cy, down)]
}

/// 大きさ `size` の箱を範囲 `range` (`low`..`high`) の真ん中に置いた左端 (Windows 実機 guest/dialog.golden の center_dx: 割り算は切り捨て)。
///
/// # 契約
/// - 拒む: 左端が 32 ビットに収まらなければ `None`
/// - 後: `low` + (`high` - `low` - `size`) / 2 (0 へ向けて切り捨て) @kani(user_dialog_centered)
#[must_use]
pub fn centered(range: Range<i32>, size: i32) -> Option<i32> {
    let Range { start: low, end: high } = range;
    let room = i64::from(high).checked_sub(i64::from(low))?.checked_sub(i64::from(size))?;
    i32::try_from(i64::from(low).checked_add(room.checked_div(2)?)?).ok()
}

/// テンプレートの書体のポイントの LOGFONT の高さ (-MulDiv(ポイント, Ratio { num: LOGPIXELSY, den: 72 }))。
///
/// # 契約
/// - 後: 8 ポイントは -11 (Windows 実機 guest/dialog.golden の font.height) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub fn font_height(points: u16) -> i32 {
    mul_div(i32::from(points), Ratio { num: LOGPIXELSY, den: 72 }).saturating_neg()
}
