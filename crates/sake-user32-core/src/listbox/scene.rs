//! 一覧のクライアントの絵と、長方形の計算。

use core::num::TryFromIntError;

use sake_num::{Absent, OrAbsent};
use sake_gdi32_core::surface::Area;
use sake_geom::{Point, Rect, Size};

use super::ListBox;
use crate::styles::WS_VSCROLL;

/// 文字の左の位置。
const TEXT_LEFT: i64 = 2;
/// 縦の棒の幅。
const BAR: i64 = 17;

/// クライアントを描くのに要るもの。
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// 項目と選び。
    pub list: &'a ListBox,
    /// 一行の高さ。
    pub height: u32,
    /// クライアントの大きさ。
    pub size: Size<u32>,
    /// フォーカスの印を描くか。
    pub marked: bool,
}

/// クライアントの絵の一筆 (描く順)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stroke<'a> {
    /// 全体の背景を親のブラシで塗る。
    Back(Area),
    /// 選びの帯を COLOR_HIGHLIGHT で塗る。
    Band(Area),
    /// 項目の文字。
    Label {
        /// 左上。
        at: (i64, i64),
        /// 文字。
        text: &'a [u8],
        /// 選んだ項目か (文字の色が変わる)。
        chosen: bool,
    },
    /// フォーカスの点線 (下の色を反転する)。
    Mark(Area),
}

/// 項目と、先頭の項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 項目の番号。
    pub index: usize,
    /// 一番上の項目。
    pub top: usize,
}

/// 項目 `row` の、幅 `width`・行の高さ `height` の一覧での長方形。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 幅いっぱいの行 @test(an_item_rect_is_a_whole_row)
#[must_use]
pub fn item_rect(Row { index, top }: Row, Size { width, height }: Size<u32>) -> Option<Rect<i32>> {
    let row = i32::try_from(i64::try_from(index).ok()?.checked_sub(i64::try_from(top).ok()?)?).ok()?;
    let height = i32::try_from(height).ok()?;
    let top = row.checked_mul(height)?;
    Some(Rect { left: 0, top, right: i32::try_from(width).ok()?, bottom: top.checked_add(height)? })
}

/// クライアントの絵: 背景、見える行の項目 (選んだ行は帯を敷く)、フォーカスの印。
///
/// # 契約
/// - 後: 背景を塗ってから、行ごとに帯と文字、最後に印 @test(the_picture_shows_the_visible_rows)
#[must_use]
pub fn strokes<'a>(scene: &Scene<'a>) -> Vec<Stroke<'a>> {
    let width = i64::from(scene.size.width);
    let height = i64::from(scene.height);
    let row = |at: usize| {
        let at = match i64::try_from(at) {
            Ok(at) => at,
            Err(TryFromIntError { .. }) => i64::MAX,
        };
        Area::at(Point { x: 0, y: at.saturating_mul(height) }, Size { width, height })
    };
    let mut strokes = vec![Stroke::Back(Area::at(Point { x: 0, y: 0 }, Size { width, height: i64::from(scene.size.height) }))];
    let shown = match usize::try_from(scene.size.height.checked_div(scene.height).absent(Absent::DividedByZero, 0)) {
        Ok(rows) => rows,
        Err(TryFromIntError { .. }) => usize::MAX,
    };
    for (at, item) in scene.list.items().iter().enumerate().skip(scene.list.top()).take(shown) {
        let area = row(at.saturating_sub(scene.list.top()));
        let chosen = scene.list.selected() == Some(at);
        if chosen {
            strokes.push(Stroke::Band(area));
        }
        strokes.push(Stroke::Label { at: (TEXT_LEFT, area.top), text: &item.text, chosen });
    }
    let mark = scene.list.marked().checked_sub(scene.list.top()).filter(|at| scene.marked && *at < shown.max(1));
    if let Some(at) = mark {
        strokes.push(Stroke::Mark(row(at)));
    }
    strokes
}

/// クライアント `client` の右の縦の棒の所。
///
/// # 契約
/// - 後: クライアントの右隣の、同じ高さの幅 17 の長方形 @test(the_bar_sits_beside_the_client)
#[must_use]
pub const fn bar_area(client: Area) -> Area {
    Area::at(Point { x: client.right, y: client.top }, Size { width: BAR, height: client.bottom.saturating_sub(client.top) })
}

/// 画面の長方形 `rect` を `origin` を原点にした描く面の長方形にする。
///
/// # 契約
/// - 後: 原点を引いた長方形 @test(the_bar_sits_beside_the_client)
#[must_use]
pub fn relative_area(rect: Rect<i32>, origin: Point<i32>) -> Area {
    let across = |x: i32| i64::from(x).saturating_sub(i64::from(origin.x));
    let down = |y: i32| i64::from(y).saturating_sub(i64::from(origin.y));
    Area { left: across(rect.left), top: down(rect.top), right: across(rect.right), bottom: down(rect.bottom) }
}

/// 様式 `style` に縦の棒を付け (`bar`) たり外したりしたもの。
///
/// # 契約
/// - 後: WS_VSCROLL だけを替える @test(only_the_bar_bit_changes)
#[must_use]
pub const fn with_bar(style: u32, bar: bool) -> u32 {
    if bar { style | WS_VSCROLL } else { style & !WS_VSCROLL }
}

/// 様式 `style` に縦の棒があるか。
///
/// # 契約
/// - 後: WS_VSCROLL があれば真 @test(only_the_bar_bit_changes)
#[must_use]
pub const fn has_bar(style: u32) -> bool {
    style & WS_VSCROLL != 0
}

/// マウスのメッセージの lParam の、クライアントの行の位置。
///
/// # 契約
/// - 拒む: クライアントより上は `None`
/// - 後: 上の語の値 @test(a_point_gives_its_row)
#[must_use]
pub fn point_row(lparam: u32) -> Option<u32> {
    let [_, _, low, high] = lparam.to_le_bytes();
    u32::try_from(i16::from_le_bytes([low, high])).ok()
}
