//! ウィンドウの間で座標を移す計算 (MapWindowPoints、子の WM_MOVE)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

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

/// `point` を `by` だけ動かした点。
///
/// # 契約
/// - 後: 成分ごとの和 (32 ビットで回る) @test(translations_wrap_and_undo)
#[must_use]
pub const fn translated(point: Point<i32>, by: Point<i32>) -> Point<i32> {
    Point { x: point.x.wrapping_add(by.x), y: point.y.wrapping_add(by.y) }
}

/// 長方形の幅と高さ (32 ビットで回る。裏返しは負)。
///
/// # 契約
/// - 後: 右と左の差と、下と上の差 @test(translations_wrap_and_undo)
#[must_use]
pub const fn extent(rect: Rect<i32>) -> Size<i32> {
    Size { width: rect.right.wrapping_sub(rect.left), height: rect.bottom.wrapping_sub(rect.top) }
}

/// 全画面にするウィンドウの、前のウィンドウとクライアントと画面の長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    /// 前のウィンドウの長方形。
    pub window: Rect<i32>,
    /// 前のクライアントの長方形。
    pub client: Rect<i32>,
    /// 画面の長方形。
    pub screen: Rect<i32>,
}

/// 全画面にしたウィンドウのクライアントの長方形。大きさが変われば画面の全体、同じなら前の枠の幅が残る。
///
/// # 契約
/// - 拒む: 枠の幅を足した辺が 32 ビットに収まらなければ `None`
/// - 後: 上の長方形 (guest/d3d8full.golden) @test(a_spread_window_keeps_its_frame_only_at_the_same_size)
#[must_use]
pub fn spread_client(Spread { window, client, screen }: Spread) -> Option<Rect<i32>> {
    if extent(window) != extent(screen) {
        return Some(screen);
    }
    let shifted = |edge: i32, from: i32, to: i32| edge.checked_sub(from).and_then(|inset| to.checked_add(inset));
    Some(Rect {
        left: shifted(client.left, window.left, screen.left)?,
        top: shifted(client.top, window.top, screen.top)?,
        right: shifted(client.right, window.right, screen.right)?,
        bottom: shifted(client.bottom, window.bottom, screen.bottom)?,
    })
}
