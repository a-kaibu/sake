//! 三角形の角の並べ替えと、大きすぎる三角形の分割。

use super::*;

/// 三角形が `clip` に掛かるか (端が接するだけでは掛からない)。
pub(super) fn touches(corners: &[Corner; 3], clip: Rect<i64>) -> bool {
    let xs = corners.map(|corner| i64::from(corner.x));
    let ys = corners.map(|corner| i64::from(corner.y));
    let least = |values: [i64; 3]| values.into_iter().min().absent(Absent::Empty, 0);
    let most = |values: [i64; 3]| values.into_iter().max().absent(Absent::Empty, 0);
    least(xs) < clip.right && most(xs) > clip.left && least(ys) < clip.bottom && most(ys) > clip.top
}

/// 辺が長すぎる三角形を分ける辺と向かいの頂点 (`[p, q, o]` の順の番号)。分けないなら `None`。
///
/// # 契約
/// - 後: どの辺も縦横が 2^14 以下か面積が無ければ `None`。他は長さの 2 乗が一番大きい辺の両端と、向かいの頂点 @test(only_long_triangles_are_split)
#[must_use]
pub(super) fn longest(corners: [Corner; 3]) -> Option<[usize; 3]> {
    let [a, b, c] = corners;
    let apart = |from: i32, to: i32| {
        let (low, high) = (from.min(to), from.max(to));
        i64::from(high.wrapping_sub(low))
    };
    let edges = [(a, b), (a, c), (b, c)].map(|(from, to)| (apart(from.x, to.x), apart(from.y, to.y)));
    if edges.iter().all(|&(across, down)| across <= WIDE && down <= WIDE) || area(a, b, c) == 0 {
        return None;
    }
    let [ab, ac, bc] = edges.map(|(across, down)| across.wrapping_mul(across).wrapping_add(down.wrapping_mul(down)));
    Some(match () {
        () if ab <= ac && ac <= bc => [2, 1, 0],
        () if ab <= ac => [0, 2, 1],
        () if ab > bc => [0, 1, 2],
        () => [2, 1, 0],
    })
}

/// 二つの頂点の中点。各値は単精度で計算して、遠い方へ丸める。
pub(super) fn middle(p: Corner, q: Corner) -> Corner {
    let halfway = |p: i32, q: i32| {
        let (p, q) = (f32_from_i32_exact(p), f32_from_i32_exact(q));
        i32::clamped(round_fixed((q - p) * 0.5 + p))
    };
    let mut color = p.color;
    for (slot, &other) in color.iter_mut().zip(q.color.iter()) {
        *slot = u16::clamped(halfway(i32::from(*slot), i32::from(other)));
    }
    Corner { x: halfway(p.x, q.x), y: halfway(p.y, q.y), color }
}

/// 赤・緑・青の 0xff00 を超える値を 0xff00 にする。
pub(super) fn bounded(corner: &mut Corner) {
    let [blue, green, red, _] = &mut corner.color;
    for value in [blue, green, red] {
        *value = (*value).min(0xff00);
    }
}

/// 番号の三つの頂点。
pub(super) fn picked(corners: &[Corner], [first, second, third]: [usize; 3]) -> Option<[Corner; 3]> {
    Some([*corners.get(first)?, *corners.get(second)?, *corners.get(third)?])
}
