//! ウィンドウの間で座標を移す計算 (MapWindowPoints、子の WM_MOVE)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::Point;

/// `corner` の、`origin` を原点にした座標。
///
/// # 契約
/// - 後: 成分ごとの差 (32 ビットで回る。guest/childwin.golden の WM_MOVE) @test(points_move_by_the_origin_difference)
#[must_use]
pub const fn relative(corner: Point<i32>, origin: Point<i32>) -> Point<i32> {
    Point { x: corner.x.wrapping_sub(origin.x), y: corner.y.wrapping_sub(origin.y) }
}

/// (x, y) の 32 ビットの組を `by` だけ動かしたバイト。
///
/// # 契約
/// - 後: 各々の x に `by.x`、y に `by.y` を (折り返して) 足した、4 の倍数まで切り詰めた長さのバイト @test(points_move_by_the_origin_difference) @kani(user_family_points_moved)
#[must_use]
pub fn moved_points(bytes: &[u8], by: Point<i32>) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let (words, _) = bytes.as_chunks::<4>();
    for (index, word) in words.iter().enumerate() {
        let value = i32::from_le_bytes(*word);
        let delta = if index % 2 == 0 { by.x } else { by.y };
        out.extend_from_slice(&value.wrapping_add(delta).to_le_bytes());
    }
    out
}

/// 点を一つの語に詰めたもの (点の lParam と MapWindowPoints の戻り値)。
///
/// # 契約
/// - 後: x の下位 16 ビットを下位に、y の下位 16 ビットを上位に並べた値 @test(the_answer_packs_both_differences)
#[must_use]
pub const fn point_word(point: Point<i32>) -> u32 {
    let ([x0, x1, ..], [y0, y1, ..]) = (point.x.to_le_bytes(), point.y.to_le_bytes());
    u32::from_le_bytes([x0, x1, y0, y1])
}

/// 点 `count` 個の (x, y) の組のバイト数。
///
/// # 契約
/// - 後: `count` の 8 倍 (端で止まる) @test(the_answer_packs_both_differences)
#[must_use]
pub const fn points_bytes(count: u32) -> u32 {
    count.saturating_mul(8)
}

/// 二つの点の 64 ビットの差 `corner - origin`。
///
/// # 契約
/// - 後: 成分ごとの差 (桁あふれしない) @test(wide_differences_are_exact)
#[must_use]
pub fn wide_difference(corner: Point<i32>, origin: Point<i32>) -> Point<i64> {
    Point { x: i64::from(corner.x).saturating_sub(i64::from(origin.x)), y: i64::from(corner.y).saturating_sub(i64::from(origin.y)) }
}
