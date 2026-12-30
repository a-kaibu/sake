//! ダイアログの単位と書体の高さの換え方。

pub mod begin;
pub mod calls;
pub mod defid;
pub mod end;
pub mod guestchild;
#[cfg(test)]
mod fake;
pub mod keyboard;
pub mod layout;
pub mod modal;
pub mod navigate;
pub mod number;
pub mod open;
pub mod press;
pub mod proc;
pub mod relay;
pub mod show;
pub mod state;
pub mod tab;
pub mod text;
pub mod walk;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub mod window;

use crate::styles::WS_BORDER;
use crate::template::Styles;
use sake_num::{Ratio, mul_div};
use std::ops::Range;

/// 画面の縦の論理の点の数 (LOGPIXELSY)。
const LOGPIXELSY: i32 = 96;

/// DC_HASDEFID。
const DC_HASDEFID: u32 = 0x534B;
/// 既定の番号を決めていないダイアログの番号 (IDOK)。
const IDOK: u32 = 1;

/// DM_GETDEFID の答え。`id` は既定の押しボタンか DM_SETDEFID が決めた番号 (Windows 実機 guest/dlgnodef.golden)。
///
/// # 契約
/// - 後: 決めていなければ IDOK と DC_HASDEFID、番号 0 なら 0、他は番号の下位の語と DC_HASDEFID @test(dialog::tests::the_default_id_is_tagged)
#[must_use]
pub const fn default_id_answer(id: Option<u32>) -> u32 {
    match id {
        Some(0) => 0,
        Some(id) => DC_HASDEFID << 16 | (id & 0xFFFF),
        None => DC_HASDEFID << 16 | IDOK,
    }
}

/// WM_COMMAND の wParam の下の語に入る、ボタンの番号 `id`。
///
/// # 契約
/// - 後: 番号の下位の 16 ビット @test(a_command_carries_the_low_word)
#[must_use]
pub const fn command_id(id: u32) -> u32 {
    id & 0xFFFF
}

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

/// WS_EX_STATICEDGE。
const WS_EX_STATICEDGE: u32 = 0x0002_0000;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

/// ダイアログの子の一覧の様式: WS_BORDER は WS_EX_CLIENTEDGE に替わる (Windows 実機 guest/dlglist.golden)。
///
/// # 契約
/// - 後: WS_BORDER があれば、それを外して WS_EX_CLIENTEDGE を足した様式。無ければ同じ様式 @test(a_border_becomes_a_sunken_edge) @test(sake::guests dlglist::the_default_host_matches_windows)
#[must_use]
pub const fn sunken_border(Styles { style, ex_style }: Styles) -> Styles {
    if style & WS_BORDER == 0 {
        return Styles { style, ex_style };
    }
    Styles { style: style & !WS_BORDER, ex_style: ex_style | WS_EX_CLIENTEDGE }
}

/// ダイアログの子の、枠の幅 (WS_BORDER は 1、WS_EX_STATICEDGE は 1、WS_EX_CLIENTEDGE は 2)。
///
/// # 契約
/// - 後: 枠の幅の和 @test(child_edges_add_up) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub const fn child_edge(Styles { style, ex_style }: Styles) -> i32 {
    let border: i32 = if style & WS_BORDER != 0 { 1 } else { 0 };
    let static_edge = if ex_style & WS_EX_STATICEDGE != 0 { 1 } else { 0 };
    let client_edge = if ex_style & WS_EX_CLIENTEDGE != 0 { 2 } else { 0 };
    border.saturating_add(static_edge).saturating_add(client_edge)
}
