//! 文字の描画と一覧の、長さと位置の計算。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

/// 上端 `top` から高さ `height` の行の下端。
///
/// # 契約
/// - 後: `top + height` (端で止まる) @test(rows_stack_downwards) @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[must_use]
pub fn row_bottom(top: i64, height: u32) -> i64 {
    top.saturating_add(i64::from(height))
}

/// 高さの並びの和。
///
/// # 契約
/// - 拒む: 31 ビットに収まらなければ `None` @test(heights_add_up)
/// - 後: 和 @test(heights_add_up) @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[must_use]
pub fn total_height(heights: impl IntoIterator<Item = u32>) -> Option<i32> {
    heights.into_iter().try_fold(0i32, |sum, height| sum.checked_add(i32::try_from(height).ok()?))
}

/// 上端 `top` と高さ `height` の項目の、上端と下端。
///
/// # 契約
/// - 拒む: 31 ビットに収まらなければ `None` @test(heights_add_up)
/// - 後: `(top, top + height)` @test(heights_add_up)
#[must_use]
pub fn row_span(top: i32, height: u32) -> Option<(i32, i32)> {
    Some((top, top.checked_add(i32::try_from(height).ok()?)?))
}

/// 一行ごとの高さ `line` で `lines` 行の高さ。
///
/// # 契約
/// - 拒む: 31 ビットに収まらなければ `None` @test(lines_multiply_the_height)
/// - 後: 積 @test(lines_multiply_the_height)
#[must_use]
pub fn lines_height(line: i32, lines: impl TryInto<i32>) -> Option<i32> {
    line.checked_mul(lines.try_into().ok()?)
}

/// 左上 `at` から大きさ `size` の長方形。
///
/// # 契約
/// - 拒む: 右端か下端が 32 ビットを超えれば `None` @test(a_box_ends_after_its_size)
/// - 後: 左上が `at`、右下が大きさを足した所 @test(a_box_ends_after_its_size) @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
#[must_use]
pub fn box_at(at: Point<i32>, size: Size<i32>) -> Option<Rect<i32>> {
    Some(Rect { left: at.x, top: at.y, right: at.x.checked_add(size.width)?, bottom: at.y.checked_add(size.height)? })
}

/// 左端 `left` から右端 `right` までの、文字を置ける幅。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None` @test(a_width_is_the_distance)
/// - 後: `right - left` @test(a_width_is_the_distance)
#[must_use]
pub const fn width_between(Point { x: left, y: right }: Point<i32>) -> Option<i32> {
    right.checked_sub(left)
}

/// `units` 単位の UTF-16 の文字のバイトの数。
///
/// # 契約
/// - 後: 2 倍 (端で止まる) @test(wide_text_takes_two_bytes_a_unit)
#[must_use]
pub const fn wide_bytes(units: usize) -> usize {
    units.saturating_mul(2)
}

/// 終わりの 0 を含めた、`units` 単位の UTF-16 の文字の入れ物のバイトの数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None` @test(wide_text_takes_two_bytes_a_unit)
/// - 後: `(units + 1) * 2` @test(wide_text_takes_two_bytes_a_unit) @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[must_use]
pub fn wide_room(units: usize) -> Option<u32> {
    u32::try_from(units).ok()?.checked_add(1)?.checked_mul(2)
}

/// 符号を反転した位置。
///
/// # 契約
/// - 後: x と y の符号を反転 (端で折り返す) @test(an_origin_moves_back)
#[must_use]
pub const fn negated(at: Point<i32>) -> Point<i32> {
    Point { x: at.x.wrapping_neg(), y: at.y.wrapping_neg() }
}

/// 欄の辺 `from` から `to` までの、親の大きさ `room` で切った見える長さ。
///
/// # 契約
/// - 拒む: 始めが負か、見える長さが無ければ `None` @test(a_side_is_cut_by_the_room)
/// - 後: `min(to, room) - from` @test(a_side_is_cut_by_the_room) @test(sake::guests japan::wizmemo::the_japanese_host_matches_windows)
#[must_use]
pub fn visible_side(Point { x: from, y: to }: Point<i64>, room: u32) -> Option<u32> {
    u32::try_from(to.min(i64::from(room)).saturating_sub(from)).ok().filter(|side| *side != 0 && from >= 0)
}

/// 欄の辺 `from` から `to` までの、縁の幅 `edge` の内側の端 (欄の左上から)。
///
/// # 契約
/// - 後: `to - from - edge` (端で止まる) @test(a_side_is_cut_by_the_room)
#[must_use]
pub const fn inner_far(Point { x: from, y: to }: Point<i64>, edge: i64) -> i64 {
    to.saturating_sub(from).saturating_sub(edge)
}
