//! 座標の端の値の組み合わせ (全て調べる試験の入力)。

use sake_geom::{Point, Rect};

const COORDS: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

/// 各軸に i32 の両端・-1・0・1 を取る 25 点を一度ずつ返す。
pub(crate) fn points() -> impl Iterator<Item = Point<i32>> {
    COORDS.into_iter().flat_map(|x| COORDS.into_iter().map(move |y| Point { x, y }))
}

/// 25 点から独立に選んだ対角二点を、順序と逆転を保って一度ずつ返す。
pub(crate) fn rectangles() -> impl Iterator<Item = Rect<i32>> {
    points().flat_map(|a| points().map(move |b| Rect { left: a.x, top: a.y, right: b.x, bottom: b.y }))
}

/// i64 上で正確な和を求め、下位の 4 バイトを読む。
pub(crate) fn shifted(value: i32, delta: i64) -> i32 {
    let [a, b, c, d, ..] = i64::from(value).saturating_add(delta).to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}
