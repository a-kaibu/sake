//! メニューの行の項目の並べ方。

use sake_geom::Point;
use sake_geom::Rect;

#[cfg(test)]
mod tests;

/// メニューの行の全体の、行の高さの和に足す高さ (guest/menu.golden の上の枠の幅)。
pub const BAR_EXTRA: i32 = 1;
/// 行の右の端から、項目の右が入ってはいけない幅 (guest/menu.golden の wrap.cx の行と chars の行)。
pub const WRAP_ROOM: i32 = 7;

/// 項目を並べる所。
#[derive(Clone, Copy, Debug)]
pub struct Strip {
    /// 行の左端と最初の行の上。
    pub at: Point<i32>,
    /// 行の右端。
    pub right: i32,
    /// 行の高さ。
    pub item_height: i32,
}

/// 行の初めの項目が一つで行に収まらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow;

/// 並べた行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 項目の長方形。
    pub items: Vec<Rect<i32>>,
    /// 行の全体の高さ。
    pub height: i32,
}

/// 右寄せ (MFT_RIGHTJUSTIFY) の初めの項目から後ろの項目 `items` を、後ろから順に右の端 `right` へ詰める。行の上下は変えない。
///
/// Windows 実機 (guest/menuright.golden) は、後ろから詰めた位置と並べた位置を符号の無い数として比べ、大きいときだけ移す。
/// 折り返した前の行の項目は、詰めた位置が左の端より左になれば負の位置へ移り、0 以上で並べた位置より左なら動かない。
///
/// # 契約
/// - 後: 幅と上下は変えない。最後の行の項目は右の端まで詰める @test(sake::guests menuright::the_default_host_matches_windows)
pub fn justify(items: &mut [Rect<i32>], right: i32) {
    let mut edge = right;
    for item in items.iter_mut().rev() {
        let width = item.right.saturating_sub(item.left);
        let left = edge.saturating_sub(width);
        if left.cast_unsigned() > item.left.cast_unsigned() {
            item.left = left;
            item.right = edge;
        }
        edge = left;
    }
}

/// 項目を左から並べる。[`Strip::at`] は行の左端と最初の行の上、[`Strip::right`] は行の右端 (ウィンドウの左上からの座標)。
///
/// # 契約
/// - 拒む: 行の初めの項目が一つで行に収まらなければ [`Overflow`]
/// - 後: 各項目の長方形と、メニューの行の全体の高さ (行の数 × item_height + 1)。項目は右が `right - WRAP_ROOM` を越えれば次の行の左へ移る @test(sake::guests menu::the_default_host_matches_windows)
pub fn layout(widths: &[i32], Strip { at, right, item_height }: Strip) -> Result<Row, Overflow> {
    let Point { x: left, y: top } = at;
    let limit = right.saturating_sub(WRAP_ROOM);
    let mut rects = Vec::with_capacity(widths.len());
    let (mut x, mut y, mut lines) = (left, top, 1i32);
    for &width in widths {
        if x != left && x.saturating_add(width) > limit {
            x = left;
            y = y.saturating_add(item_height);
            lines = lines.saturating_add(1);
        }
        if x.saturating_add(width) > limit {
            return Err(Overflow);
        }
        rects.push(Rect { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(item_height) });
        x = x.saturating_add(width);
    }
    Ok(Row { items: rects, height: lines.saturating_mul(item_height).saturating_add(BAR_EXTRA) })
}

/// ウィンドウの左上 `corner` の分だけ項目の長方形を画面の座標にする。
///
/// # 契約
/// - 後: 四辺に左上の座標を足した長方形 @test(an_item_moves_with_its_window)
#[must_use]
pub const fn on_screen(item: Rect<i32>, corner: Point<i32>) -> Rect<i32> {
    Rect { left: item.left.saturating_add(corner.x), top: item.top.saturating_add(corner.y), right: item.right.saturating_add(corner.x), bottom: item.bottom.saturating_add(corner.y) }
}
