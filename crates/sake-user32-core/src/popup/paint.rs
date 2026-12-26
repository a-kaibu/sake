//! 開いたメニューのウィンドウの、文字を除く画素: 下地、枠、区切りの線、選んだ項目の囲み、チェックと矢印の印。
//!
//! 全て CI の Windows の画素 (`popup/draw.record`、guest/menudraw.c と同じ手順の記録) の値で、どれも灰色である。
//! 名前とアクセラレータの文字はここでは描かない。

use sake_geom::{Point, Rect, Size};

use super::Layout;

/// 下地の灰色の濃さ。
const BACKGROUND: u8 = 0xF9;
/// ウィンドウの端の 1 画素の線。
const EDGE: u8 = 0xE5;
/// 区切りの線。
const RULE: u8 = 0xD7;
/// 囲みの直線。
const OUTLINE: u8 = 0x00;
/// 区切りの項目の上の端から線まで。
const RULE_DOWN: i32 = 4;
/// ウィンドウの左右の端から区切りの線の端まで。
const RULE_IN: i32 = 9;
/// ウィンドウの左右の端から囲みの端まで。
const OUTLINE_IN: i32 = 6;
/// 囲みの角の一辺。
const CORNER: i32 = 4;

/// チェックの印の、項目の左上からの位置。
const CHECK_AT: Point<i32> = Point { x: 9, y: 8 };
const CHECK: &[&[u8]] = &[
    &[0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xA5, 0xEB],
    &[0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0x8A, 0x44, 0xF9],
    &[0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9, 0x8A, 0x44, 0xEB, 0xF9],
    &[0xDD, 0x37, 0xDE, 0xF9, 0xF9, 0x8A, 0x44, 0xEB, 0xF9, 0xF9],
    &[0xF9, 0xA5, 0x37, 0xDE, 0x8A, 0x44, 0xEB, 0xF9, 0xF9, 0xF9],
    &[0xF9, 0xF9, 0xA5, 0x28, 0x44, 0xEB, 0xF9, 0xF9, 0xF9, 0xF9],
    &[0xF9, 0xF9, 0xF9, 0xCF, 0xEB, 0xF9, 0xF9, 0xF9, 0xF9, 0xF9],
];

/// サブメニューの矢印の左の端の、項目の右の端からの距離と、項目の上の端からの距離。
const ARROW_BACK: i32 = 18;
const ARROW_DOWN: i32 = 7;
const ARROW: &[&[u8]] = &[
    &[0xC1, 0xCF, 0xF9, 0xF9, 0xF9],
    &[0x97, 0x28, 0xCF, 0xF9, 0xF9],
    &[0xF9, 0x8A, 0x28, 0xCF, 0xF9],
    &[0xF9, 0xF9, 0x8A, 0x28, 0xCF],
    &[0xF9, 0xF9, 0xF9, 0x52, 0x37],
    &[0xF9, 0xF9, 0x8A, 0x28, 0xCF],
    &[0xF9, 0x8A, 0x28, 0xCF, 0xF9],
    &[0x97, 0x28, 0xCF, 0xF9, 0xF9],
    &[0xB4, 0xCF, 0xF9, 0xF9, 0xF9],
];

const TOP_LEFT: &[&[u8]] = &[&[0xF9, 0xDA, 0x3E, 0x10], &[0xDA, 0x10, 0x7D, 0xE9], &[0x4D, 0x8D, 0xF9, 0xF9], &[0x00, 0xE9, 0xF9, 0xF9]];
const TOP_RIGHT: &[&[u8]] = &[&[0x00, 0x4E, 0xDA, 0xF9], &[0xE9, 0x8C, 0x10, 0xDA], &[0xF9, 0xF9, 0x7C, 0x3E], &[0xF9, 0xF9, 0xE9, 0x10]];
const BOTTOM_LEFT: &[&[u8]] = &[&[0x10, 0xE9, 0xF9, 0xF9], &[0x3E, 0x7C, 0xF9, 0xF9], &[0xDA, 0x10, 0x8C, 0xE9], &[0xF9, 0xDA, 0x4E, 0x00]];
const BOTTOM_RIGHT: &[&[u8]] = &[&[0xF9, 0xF9, 0xE9, 0x00], &[0xF9, 0xF9, 0x8C, 0x4E], &[0xE9, 0x7C, 0x10, 0xDA], &[0x10, 0x3E, 0xDA, 0xF9]];

/// 項目の、文字の他に描くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// 区切り。
    Separator,
    /// 文字だけの項目 (灰色の項目も、文字の他は同じ)。
    Plain,
    /// チェックのある、選べる項目。
    Checked,
    /// サブメニューのある、選べる項目。
    Submenu,
}

/// 一色で塗る長方形 (ウィンドウの左上から)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    /// 塗る所。
    pub at: Rect<i32>,
    /// 赤・緑・青に同じ値を使う灰色の濃さ。
    pub shade: u8,
}

/// 並べた項目 `layout` の種類 `marks` と、選んでいる項目の位置 `selected` から、後のものを上に塗る長方形の列。
/// 項目の数と `marks` の数が違うか、`selected` が項目でないか区切りなら `None`。
#[must_use]
pub fn paint(layout: &Layout, marks: &[Mark], selected: Option<usize>) -> Option<Vec<Fill>> {
    if layout.rows.len() != marks.len() {
        return None;
    }
    let size = layout.size;
    let mut fills = frame(size);
    for (row, mark) in layout.rows.iter().zip(marks) {
        match mark {
            Mark::Separator => {
                let top = row.top.saturating_add(RULE_DOWN);
                let across = Rect { left: RULE_IN, top, right: size.width.saturating_sub(RULE_IN), bottom: top.saturating_add(1) };
                fills.push(Fill { at: across, shade: RULE });
            }
            Mark::Plain => {}
            Mark::Checked => {
                let at = Point { x: row.left.saturating_add(CHECK_AT.x), y: row.top.saturating_add(CHECK_AT.y) };
                stamp(&mut fills, at, CHECK);
            }
            Mark::Submenu => {
                let at = Point { x: row.right.saturating_sub(ARROW_BACK), y: row.top.saturating_add(ARROW_DOWN) };
                stamp(&mut fills, at, ARROW);
            }
        }
    }
    if let Some(at) = selected {
        if marks.get(at) == Some(&Mark::Separator) {
            return None;
        }
        outline(&mut fills, size, *layout.rows.get(at)?);
    }
    Some(fills)
}

/// 下地と、ウィンドウの端の線。
fn frame(Size { width, height }: Size<i32>) -> Vec<Fill> {
    let whole = Rect { left: 0, top: 0, right: width, bottom: height };
    let inside = Rect { left: 1, top: 1, right: width.saturating_sub(1), bottom: height.saturating_sub(1) };
    vec![Fill { at: whole, shade: EDGE }, Fill { at: inside, shade: BACKGROUND }]
}

/// 左上を `at` にして、画素の表 `rows` のうち下地でない画素を塗る。
fn stamp(fills: &mut Vec<Fill>, at: Point<i32>, rows: &[&[u8]]) {
    for (top, row) in (at.y..).zip(rows) {
        for (left, &shade) in (at.x..).zip(row.iter()) {
            if shade != BACKGROUND {
                fills.push(Fill { at: Rect { left, top, right: left.saturating_add(1), bottom: top.saturating_add(1) }, shade });
            }
        }
    }
}

/// 項目 `row` の角の丸い 1 画素の囲み。
fn outline(fills: &mut Vec<Fill>, size: Size<i32>, row: Rect<i32>) {
    let left = OUTLINE_IN;
    let right = size.width.saturating_sub(OUTLINE_IN);
    let (top, bottom) = (row.top, row.bottom);
    let (inner_left, inner_right) = (left.saturating_add(CORNER), right.saturating_sub(CORNER));
    let (inner_top, inner_bottom) = (top.saturating_add(CORNER), bottom.saturating_sub(CORNER));
    let lines = [
        Rect { left: inner_left, top, right: inner_right, bottom: top.saturating_add(1) },
        Rect { left: inner_left, top: bottom.saturating_sub(1), right: inner_right, bottom },
        Rect { left, top: inner_top, right: left.saturating_add(1), bottom: inner_bottom },
        Rect { left: right.saturating_sub(1), top: inner_top, right, bottom: inner_bottom },
    ];
    fills.extend(lines.map(|at| Fill { at, shade: OUTLINE }));
    stamp(fills, Point { x: left, y: top }, TOP_LEFT);
    stamp(fills, Point { x: inner_right, y: top }, TOP_RIGHT);
    stamp(fills, Point { x: left, y: inner_bottom }, BOTTOM_LEFT);
    stamp(fills, Point { x: inner_right, y: inner_bottom }, BOTTOM_RIGHT);
}

#[cfg(test)]
mod tests;
