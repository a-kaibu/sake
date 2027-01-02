//! ComboBox の欄の高さと、項目の高さと一覧の長方形の問い (Windows 実機 guest/combomake.golden)。
//!
//! 欄の高さは文字の高さに 8 を足したもの。項目の高さは、番号 -1 の欄が欄の高さから 6 を、一覧の項目が 8 を引いたもの (文字の高さ)。
//! CB_GETDROPPEDCONTROLRECT は欄の下に、作るときに渡した高さと既定の書体の欄の高さの差の一覧を置いた長方形。

use sake_geom::{Rect, Size};
use sake_raster::color::Rgb;

use sake_raster::gdi::region::Area;

use crate::look::{Draw, Ink};

use super::style::COMBO_EXTRA_HEIGHT;

/// CB_GETITEMHEIGHT の欄そのものの番号。
const FIELD: u32 = u32::MAX;
/// 欄の番号の答えを欄の高さから引く量。
const FIELD_EDGES: i32 = 6;

/// CB_GETITEMHEIGHT の問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemQuery {
    /// 欄の今のウィンドウの長方形。
    pub window: Rect<i32>,
    /// 問われた番号。
    pub which: u32,
    /// 項目の数。
    pub count: u32,
}

/// 文字の高さ `cell` の欄の高さ。
///
/// # 契約
/// - 後: `cell` に 8 を足したもの (32 ビットの端で止まる) @test(a_field_is_the_cell_and_eight)
#[must_use]
pub const fn field_height(cell: i32) -> i32 {
    cell.saturating_add(COMBO_EXTRA_HEIGHT)
}

/// 項目の高さの問いの答え。
///
/// # 契約
/// - 拒む: 欄 (-1) でも、0 でも項目の数より小さい番号でもなければ `None` (Windows で測っていない)
/// - 後: 欄は高さから 6、項目は 8 を引いたもの @test(an_item_is_lower_than_the_field)
#[must_use]
pub const fn item_height(query: ItemQuery) -> Option<i32> {
    let field = query.window.bottom.saturating_sub(query.window.top);
    match query.which {
        FIELD => Some(field.saturating_sub(FIELD_EDGES)),
        which if which == 0 || which < query.count => Some(field.saturating_sub(COMBO_EXTRA_HEIGHT)),
        _ => None,
    }
}

/// CB_GETDROPPEDCONTROLRECT の問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drop {
    /// 今の欄のウィンドウの長方形。
    pub window: Rect<i32>,
    /// 作るときに渡した高さ。
    pub requested: i32,
    /// 既定の書体の欄の高さ。
    pub initial: i32,
}

/// 開いた一覧まで含む長方形。
///
/// # 契約
/// - 後: 欄の下に、渡した高さから既定の書体の欄の高さを引いた一覧を足した長方形 @test(the_list_hangs_below_the_field)
#[must_use]
pub const fn dropped_rect(drop: Drop) -> Rect<i32> {
    let list = drop.requested.saturating_sub(drop.initial);
    Rect { bottom: drop.window.bottom.saturating_add(list), ..drop.window }
}

/// 中の Edit の文字の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// Edit のクライアントの大きさ。
    pub size: Size<u32>,
    /// 行の上。
    pub top: i64,
    /// 行の高さ。
    pub height: i64,
    /// DC の背景の色。
    pub color: Rgb,
}

/// 文字の行をクライアントの幅いっぱいに背景の色で塗る並び (guest/comboshow.golden の画素)。
///
/// # 契約
/// - 後: 左右はクライアントの全体、上下は行 @test(a_band_spans_the_client)
#[must_use]
pub fn band_ops<B>(band: Band) -> Vec<Draw<B>> {
    let area = Area { left: 0, top: band.top, right: i64::from(band.size.width), bottom: band.top.saturating_add(band.height) };
    vec![Draw::Fill(area, Ink::Given(band.color))]
}

/// 親の長方形と、その中の子の長方形 (どちらも画面の座標)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nested {
    /// 親。
    pub outer: Rect<i32>,
    /// 子。
    pub inner: Rect<i32>,
}

/// 親の左上からの子の位置と大きさ (SetWindowPos に渡す値)。
///
/// # 契約
/// - 後: 左上の差と、子の幅と高さ @test(a_child_is_placed_from_the_parent)
#[must_use]
pub const fn placed_from(nested: Nested) -> [i32; 4] {
    let Nested { outer, inner } = nested;
    [inner.left.saturating_sub(outer.left), inner.top.saturating_sub(outer.top), inner.right.saturating_sub(inner.left), inner.bottom.saturating_sub(inner.top)]
}

#[cfg(test)]
mod tests;
