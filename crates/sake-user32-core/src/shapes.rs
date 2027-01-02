//! ウィンドウの長方形と点の計算。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

/// 長方形の左・上・幅・高さ。
///
/// # 契約
/// - 後: 左上と、右下との差 (32 ビットで回る) @test(a_rect_splits_into_place_and_size)
#[must_use]
pub const fn xywh(rect: Rect<i32>) -> [i32; 4] {
    [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)]
}

/// ある点から別の点への移り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// 元の点。
    pub from: Point<i32>,
    /// 先の点。
    pub to: Point<i32>,
}

impl Move {
    /// 移りの量。
    ///
    /// # 契約
    /// - 後: `to - from` (32 ビットで回る) @test(a_move_is_the_difference)
    #[must_use]
    pub const fn offset(self) -> Point<i32> {
        Point { x: self.to.x.wrapping_sub(self.from.x), y: self.to.y.wrapping_sub(self.from.y) }
    }
}

/// 高さだけを `height` にした長方形。
///
/// # 契約
/// - 後: 下端は上端に高さを足した所 @test(a_rect_takes_a_new_size)
#[must_use]
pub const fn heightened(rect: Rect<i32>, height: i32) -> Rect<i32> {
    Rect { bottom: rect.top.wrapping_add(height), ..rect }
}

/// クライアントの中の長方形 `area` を、左上が `origin` の画面の座標にする。
///
/// # 契約
/// - 後: 四辺に `origin` の左上を足した所 (32 ビットの端で止まる) @test(an_area_shifts_by_the_origin)
#[must_use]
pub const fn placed_in(origin: Rect<i32>, area: Rect<i32>) -> Rect<i32> {
    Rect {
        left: origin.left.saturating_add(area.left),
        top: origin.top.saturating_add(area.top),
        right: origin.left.saturating_add(area.right),
        bottom: origin.top.saturating_add(area.bottom),
    }
}

/// 点 `from` から `by` だけ動いた点。
///
/// # 契約
/// - 後: 軸ごとの和 (32 ビットの端で止まる) @test(a_point_is_nudged)
#[must_use]
pub const fn nudged(from: Point<i32>, by: Size<i32>) -> Point<i32> {
    Point { x: from.x.saturating_add(by.width), y: from.y.saturating_add(by.height) }
}

/// `origin` を原点にした、長方形の左上と大きさ (64 ビットで引く)。
///
/// # 契約
/// - 後: 左上は `origin` との差、大きさは負なら 0 @test(a_rect_is_seen_from_an_origin)
#[must_use]
pub fn relative(origin: Point<i32>, rect: Rect<i32>) -> (Point<i64>, Size<i64>) {
    let Size { width, height } = rect.size();
    let back = backwards(origin);
    let at = Point { x: back.x.saturating_add(i64::from(rect.left)), y: back.y.saturating_add(i64::from(rect.top)) };
    (at, Size { width: i64::from(width), height: i64::from(height) })
}

/// 原点へ戻る移り。
///
/// # 契約
/// - 後: 軸ごとの符号を変えた値 @test(a_rect_is_seen_from_an_origin)
#[must_use]
pub fn backwards(at: Point<i32>) -> Point<i64> {
    Point { x: i64::from(at.x).saturating_neg(), y: i64::from(at.y).saturating_neg() }
}

/// タブの左右と下の、中身と縁の間。
pub const TAB_EDGE: i32 = 4;

/// タブの中身の余白。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabBody {
    /// フォントの高さ。
    pub font: i32,
    /// 見出しの行の他の高さ。
    pub row: i32,
}

impl TabBody {
    /// タブの長方形の中身。
    ///
    /// # 契約
    /// - 後: 左右と下を [`TAB_EDGE`]、上を `font` + `row` だけ縮める (32 ビットで回る) @test(a_tab_body_is_inside)
    #[must_use]
    pub const fn inside(self, Rect { left, top, right, bottom }: Rect<i32>) -> Rect<i32> {
        Rect { left: left.wrapping_add(TAB_EDGE), top: top.wrapping_add(self.font).wrapping_add(self.row), right: right.wrapping_sub(TAB_EDGE), bottom: bottom.wrapping_sub(TAB_EDGE) }
    }
}
