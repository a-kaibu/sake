//! GradientFill の矩形と三角形の計算。
//!
//! Windows の win32kfull の手順と同じく、色は 64 ビットの固定小数点の足し算で進む。一画素の値は上の 8 ビット。
//! 規則は guest/gradtri.golden と guest/gradrect.golden で確かめている (docs/measured/gdi32.md)。

use sake_num::{Absent, Clamped, OrAbsent as _, host_len};

use super::arc::{f32_from_i32_exact, round_fixed};
use crate::division::ceil_div;
use crate::geom::Rect;

mod ink;
mod rect;

pub use ink::{Dither, Ink};
pub use rect::{Ramp, rectangle};

/// 頂点。位置は装置の座標で、色は青・緑・赤・アルファの順 (書く 32 ビットの画素のバイトの順)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Corner {
    /// 横。
    pub x: i32,
    /// 縦。
    pub y: i32,
    /// 16 ビットの色。
    pub color: [u16; 4],
}

/// 頂点の座標の端。これを超える頂点を使う呼び出しは何もせず失敗する。
const EDGE: i32 = 1 << 27;
/// 使う頂点を囲む矩形の幅か高さがこれ以上なら、辺がこれを超える三角形を分ける。
const WIDE: i64 = 0x4000;
/// 分けるときに増やせる頂点と三角形の数。超えたらそこで打ち切る (Windows の作業場所の大きさ)。
const EXTRA_CORNERS: usize = 28;
const EXTRA_TRIANGLES: usize = 56;

/// 使う頂点を囲む矩形。端を超える頂点があれば `None`。
///
/// # 契約
/// - 拒む: 座標が ±2^27 の外の頂点があれば `None` @test(coordinates_past_the_edge_are_refused)
/// - 後: `used` の番号の頂点の最小と最大。頂点の無い番号は数えない @test(sake::guests gradtri::the_default_host_matches_windows)
#[must_use]
pub fn extent(corners: &[Corner], used: impl IntoIterator<Item = u32>) -> Option<Rect<i64>> {
    let mut found: Option<Rect<i32>> = None;
    for corner in used.into_iter().filter_map(|index| corners.get(host_len(index))) {
        let Corner { x, y, .. } = *corner;
        let old = found.absent(Absent::Omitted, Rect { left: x, top: y, right: x, bottom: y });
        found = Some(Rect { left: old.left.min(x), top: old.top.min(y), right: old.right.max(x), bottom: old.bottom.max(y) });
    }
    let found = found.absent_default(Absent::Omitted);
    let inside = |value: i32| (-EDGE..=EDGE).contains(&value);
    [found.left, found.top, found.right, found.bottom].into_iter().all(inside).then(|| Rect {
        left: i64::from(found.left),
        top: i64::from(found.top),
        right: i64::from(found.right),
        bottom: i64::from(found.bottom),
    })
}

/// 青・緑・赤・アルファの足し込み。各色の値は上の 8 ビットから始まる。
pub type Sum = [u64; 4];

/// 足し込みを `times` 回の歩み `step` だけ進める (64 ビットで折り返す)。
fn advance(mut sum: Sum, step: &Sum, times: i64) -> Sum {
    for (slot, step) in sum.iter_mut().zip(step) {
        *slot = slot.wrapping_add(step.wrapping_mul(times.cast_unsigned()));
    }
    sum
}

/// 一行の区間 `[left, right)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 左の画素。
    pub left: i64,
    /// 右の端 (含まない)。
    pub right: i64,
    /// 左の画素の色の足し込み。
    pub color: Sum,
    /// 右へ一画素の歩み。
    pub step: Sum,
}

impl Span {
    /// `x` の画素の色の足し込み。[`Ink::encode`] で画素にする。
    ///
    /// # 契約
    /// - 後: 左の画素の色に `x - left` 回の歩みを足したもの @test(sake::guests gradtri::the_default_host_matches_windows)
    #[must_use]
    pub fn at(&self, x: i64) -> Sum {
        advance(self.color, &self.step, x.wrapping_sub(self.left))
    }
}

/// 塗る一つの三角形。
#[derive(Clone, Copy, Debug)]
pub struct Shade {
    /// 上、中、下の順に決めた頂点。色の起点は最初の頂点。
    corners: [Corner; 3],
    /// 起点の画素の色の足し込み (丸めの半分を含む)。
    start: Sum,
    /// 右へ一画素の歩み。
    across: Sum,
    /// 下へ一画素の歩み。
    down: Sum,
}

/// 頂点の並びを、色の起点の上の頂点、中の頂点、下の頂点にする。面積が無ければ `None`。
///
/// 同じ高さの頂点のどれが起点になるかで、切り捨てた歩みの足し込みが変わるので、Windows の比べ方のとおりにする。
fn ordered([first, second, third]: [Corner; 3]) -> Option<[Corner; 3]> {
    let (low, high) = if first.y <= second.y { (first, second) } else { (second, first) };
    let (upper, bottom) = if high.y > third.y { (third, high) } else { (high, third) };
    let (mid, top) = if low.y > upper.y { (low, upper) } else { (upper, low) };
    match area(top, mid, bottom) {
        0 => None,
        value if value > 0 => Some([top, mid, bottom]),
        _ => (area(top, bottom, mid) > 0).then_some([top, bottom, mid]),
    }
}

/// 向きの付いた面積の 2 倍。座標の差は 32 ビットで折り返す。
fn area(a: Corner, b: Corner, c: Corner) -> i64 {
    let apart = |from: i32, to: i32| i64::from(from.wrapping_sub(to));
    apart(b.y, c.y).wrapping_mul(apart(a.x, c.x)).wrapping_sub(apart(a.y, c.y).wrapping_mul(apart(b.x, c.x)))
}

/// `value * rest / det` の床 (64 ビットの積)。
fn scaled(value: i64, rest: i64, det: i64) -> i64 {
    let product = value.wrapping_mul(rest);
    let quotient = product.checked_div(det).absent(Absent::DividedByZero, 0);
    let below = product.checked_rem(det).is_some_and(|left| left < 0);
    if below { quotient.wrapping_sub(1) } else { quotient }
}

/// 面積のある 3 頂点の色の歩み。
///
/// 面の色は起点から `dX = floor(Nx * 2^48 / det)` と `dY` で進み、起点には丸めの半分を足す。
fn slopes(corners: [Corner; 3]) -> Option<Shade> {
    let [a, b, c] = corners;
    let (dx1, dx2) = (b.x.wrapping_sub(a.x), c.x.wrapping_sub(a.x));
    let (dy1, dy2) = (b.y.wrapping_sub(a.y), c.y.wrapping_sub(a.y));
    let det = dy2.wrapping_mul(dx1).wrapping_sub(dy1.wrapping_mul(dx2));
    let sign: i64 = if det < 0 { -1 } else { 1 };
    let det = i64::from(det).wrapping_mul(sign);
    let one = 1_i64 << 48;
    let (quotient, rest) = (one.checked_div(det)?, one.checked_rem(det)?);
    let offset = [0, dx1, dx2].into_iter().min().absent(Absent::Empty, 0).wrapping_add([0, dy1, dy2].into_iter().min().absent(Absent::Empty, 0));
    let offset = i64::from(offset);
    let half = (det >> 1).wrapping_add(1);
    let fraction = rest.wrapping_mul(half).wrapping_sub(offset).wrapping_sub(1).checked_div(det)?;
    let base = quotient.wrapping_mul(half).wrapping_add(offset).wrapping_add(fraction);
    let mut shade = Shade { corners, start: [0; 4], across: [0; 4], down: [0; 4] };
    let slots = shade.start.iter_mut().zip(shade.across.iter_mut()).zip(shade.down.iter_mut());
    for (((start, across), down), (&first, (&second, &third))) in slots.zip(a.color.iter().zip(b.color.iter().zip(c.color.iter()))) {
        let (d1, d2) = (i32::from(second).wrapping_sub(i32::from(first)), i32::from(third).wrapping_sub(i32::from(first)));
        let nx = i64::from(d1.wrapping_mul(dy2).wrapping_sub(d2.wrapping_mul(dy1))).wrapping_mul(sign);
        let ny = i64::from(d2.wrapping_mul(dx1).wrapping_sub(d1.wrapping_mul(dx2))).wrapping_mul(sign);
        let step = |slope: i64| scaled(slope, rest, det).wrapping_add(quotient.wrapping_mul(slope)).cast_unsigned();
        *across = step(nx);
        *down = step(ny);
        *start = (u64::from(first) << 48).wrapping_add(base.cast_unsigned());
    }
    Some(shade)
}

impl Shade {
    /// 塗る行 (上を含み下を含まない)。
    ///
    /// # 契約
    /// - 後: 頂点の y の最小から最大まで @test(sake::guests gradtri::the_default_host_matches_windows)
    #[must_use]
    pub fn rows(&self) -> (i64, i64) {
        let ys = self.corners.map(|corner| i64::from(corner.y));
        let [a, b, c] = ys;
        (a.min(b).min(c), a.max(b).max(c))
    }

    /// 行 `y` の区間。区間が無ければ `None`。
    ///
    /// 辺の x は切り上げ。水平な辺の行は、左の頂点の色 (丸めの半分を含まない) から右へ進む。
    ///
    /// # 契約
    /// - 後: 上の通り @test(a_flat_top_row_starts_without_the_rounding_half) @test(sake::guests gradtri::the_default_host_matches_windows)
    #[must_use]
    pub fn span(&self, y: i64) -> Option<Span> {
        let (top, bottom) = self.rows();
        if y < top || y >= bottom {
            return None;
        }
        let [a, b, c] = self.corners;
        let edges = [(a, b), (b, c), (c, a)];
        for (from, to) in edges {
            if from.y == to.y && i64::from(from.y) == y {
                let (left, right) = if from.x > to.x { (to, from) } else { (from, to) };
                let color = left.color.map(|value| u64::from(value) << 48);
                return Some(Span { left: i64::from(left.x), right: i64::from(right.x), color, step: self.across });
            }
        }
        let mut ends: Option<(i64, i64)> = None;
        for (from, to) in edges {
            let (upper, lower) = if to.y >= from.y { (from, to) } else { (to, from) };
            let (y0, y1) = (i64::from(upper.y), i64::from(lower.y));
            if y < y0 || y > y1 || y0 == y1 {
                continue;
            }
            let across = i64::from(lower.x).wrapping_sub(i64::from(upper.x));
            let x = i64::from(upper.x).wrapping_add(ceil_div(across.wrapping_mul(y.wrapping_sub(y0)), y1.wrapping_sub(y0)));
            ends = Some(ends.map(|(left, right)| (left.min(x), right.max(x))).absent(Absent::Omitted, (x, x)));
        }
        let (left, right) = ends?;
        let color = advance(advance(self.start, &self.across, left.wrapping_sub(i64::from(a.x))), &self.down, y.wrapping_sub(i64::from(a.y)));
        Some(Span { left, right, color, step: self.across })
    }
}

/// 三角形が `clip` に掛かるか (端が接するだけでは掛からない)。
fn touches(corners: &[Corner; 3], clip: Rect<i64>) -> bool {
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
fn longest(corners: [Corner; 3]) -> Option<[usize; 3]> {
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
fn middle(p: Corner, q: Corner) -> Corner {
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
fn bounded(corner: &mut Corner) {
    let [blue, green, red, _] = &mut corner.color;
    for value in [blue, green, red] {
        *value = (*value).min(0xff00);
    }
}

/// 番号の三つの頂点。
fn picked(corners: &[Corner], [first, second, third]: [usize; 3]) -> Option<[Corner; 3]> {
    Some([*corners.get(first)?, *corners.get(second)?, *corners.get(third)?])
}

/// 三角形の並びを、描く順の [`Shade`] にする。
///
/// `extent` は [`extent`] の矩形、`clip` は clip の囲む矩形と `extent` の重なり。答えは、最後に扱った (clip に掛かる)
/// 三角形に面積があったか。どれも掛からなければ真。頂点の色は描いた三角形の分が 0xff00 までになる。
///
/// # 契約
/// - 後: 上の通り。`extent` の幅か高さが 2^14 以上なら、後ろの三角形から順に、長い辺を二つに分けながら扱う。増えた頂点か三角形が作業場所を超えたら打ち切る @test(only_long_triangles_are_split) @test(sake::guests gradtri::the_default_host_matches_windows)
#[must_use]
pub fn triangles(mut corners: Vec<Corner>, mesh: &[[u32; 3]], extent: Rect<i64>, clip: Rect<i64>) -> (Vec<Shade>, bool) {
    let mut shades = Vec::new();
    let mut result = true;
    let split = extent.right.wrapping_sub(extent.left) >= WIDE || extent.bottom.wrapping_sub(extent.top) >= WIDE;
    // 分けるときは後ろから扱う。子は親の後ろに積み、頂点は子を扱い終えたら捨てる。
    let mut stack: Vec<([usize; 3], bool)> = mesh.iter().map(|triple| (triple.map(host_len), false)).collect();
    if !split {
        stack.reverse();
    }
    let (most_corners, most_triangles) = (corners.len().saturating_add(EXTRA_CORNERS), mesh.len().saturating_add(EXTRA_TRIANGLES));
    while let Some(&(triple, _)) = stack.last() {
        let Some(three) = picked(&corners, triple) else { break };
        if touches(&three, clip) {
            if split
                && let Some([p, q, o]) = longest(three)
                && let (Some(&from), Some(&to), Some(&opposite), Some(&across)) = (triple.get(p), triple.get(q), triple.get(o), three.get(p))
                && let Some(&other) = three.get(q)
            {
                let mid = corners.len();
                corners.push(middle(across, other));
                // 上の (q, o, m) を先に扱う。印は、扱い終えたら中点を捨てる子。
                stack.push(([from, opposite, mid], true));
                stack.push(([to, opposite, mid], false));
                if corners.len() > most_corners || stack.len() > most_triangles {
                    break;
                }
                continue;
            }
            result = match ordered(three) {
                Some(mut order) => {
                    for index in triple {
                        if let Some(corner) = corners.get_mut(index) {
                            bounded(corner);
                        }
                    }
                    order.iter_mut().for_each(bounded);
                    match slopes(order) {
                        Some(shade) => {
                            shades.push(shade);
                            true
                        }
                        None => false,
                    }
                }
                None => false,
            };
        }
        // 扱った三角形を外す。中点を作った子なら、中点と分け終えた親も外す。
        while let Some((_, owns)) = stack.pop() {
            if !owns {
                break;
            }
            corners.pop();
        }
    }
    (shades, result)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
