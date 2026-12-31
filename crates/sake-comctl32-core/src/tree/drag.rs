//! 引きずりの判定。

use sake_geom::Point;

/// 引きずりとみなす、押した点からの幅 (SM_CXDRAG と SM_CYDRAG)。
const DRAG_REACH: i32 = 4;

/// `down` で押したボタンが `at` まで動いたら引きずりか。
///
/// # 契約
/// - 後: `at` が `down` を幅だけ四方へ広げた矩形 (右と下の辺は含まない) の外なら真 (guest/treemouse.golden の reach) @test(tests::a_drag_leaves_the_square)
#[must_use]
pub const fn dragged(down: Point<i32>, at: Point<i32>) -> bool {
    !within(down.x, at.x) || !within(down.y, at.y)
}

/// `at` が `down` の前後の幅の中 (後ろの端は含まない) か。
const fn within(down: i32, at: i32) -> bool {
    at >= down.saturating_sub(DRAG_REACH) && at < down.saturating_add(DRAG_REACH)
}
