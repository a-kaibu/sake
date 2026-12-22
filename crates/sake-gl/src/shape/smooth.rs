//! 滑らかな多角形の画素 (GL_POLYGON_SMOOTH。kikizake の opengl の raster-mode-*・raster-open-*、Windows 実機) と、滑らかな形の
//! 座標。

use crate::frame::Bounds;
use crate::number::{narrow, real, whole};
use crate::state::Area;

/// Windows が窓の座標に足して持つ数。
pub const BIAS: f32 = 40960.0;

/// [`BIAS`] の整数。
const BIAS_WHOLE: i64 = 40960;

/// 滑らかな形の点: 左からと上からの長さに [`BIAS`] を足した単精度の値。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// 左から。
    pub x: f32,
    /// 上から。
    pub y: f32,
}

/// 整数の単精度の値。
///
/// # 契約
/// - 後: 最も近い値 @test(places_are_biased)
///
/// 篩型で絞らない: どの整数でも
#[must_use]
#[flux_rs::spec(fn(i64) -> f32)]
pub fn single(value: i64) -> f32 {
    narrow(real(value))
}

/// 0 へ寄せた整数。
///
/// # 契約
/// - 後: 切り捨てた整数。数でない値は 0 @test(places_are_biased)
///
/// 篩型で絞らない: どの値でも
#[must_use]
#[flux_rs::spec(fn(f32) -> i64)]
pub fn cut(value: f32) -> i64 {
    whole(f64::from(value))
}

/// [`BIAS`] を引いた、列か上からの行。
///
/// # 契約
/// - 拒む: 面の外なら `None`
/// - 後: 足した数だけ戻した所 @test(places_are_biased) @kani(gl_shape_biased)
///
/// 篩型で絞らない: どの列でも
#[must_use]
#[flux_rs::spec(fn(i64) -> Option<u32>)]
pub fn unbiased(at: i64) -> Option<u32> {
    u32::try_from(at.saturating_sub(BIAS_WHOLE)).ok()
}

/// 範囲 `low..high` の、[`BIAS`] を足した整数の範囲。
///
/// # 契約
/// - 後: 両端に同じ数を足した範囲 @test(places_are_biased)
///
/// 篩型で絞らない: どの範囲でも
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> core::ops::Range<i64>)]
pub fn biased(low: u32, high: u32) -> core::ops::Range<i64> {
    BIAS_WHOLE.saturating_add(i64::from(low))..BIAS_WHOLE.saturating_add(i64::from(high))
}

impl Place {
    /// 切り取りの座標 `clip` の、高さ `height` の面の窓 `area` での点。
    ///
    /// # 契約
    /// - 後: 大きさの半分から 1/256 を引いた倍率を掛け、w の逆数を掛け、中央を足した単精度の値 @test(places_are_biased)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    #[flux_rs::spec(fn([f32; 4], Area, u32) -> Place)]
    pub fn new([x, y, _, w]: [f32; 4], area: Area, height: u32) -> Place {
        let whole = |value: u32| single(i64::from(value));
        let (wide, high) = (whole(area.width) * 0.5, whole(area.height) * 0.5);
        let (left, bottom) = (single(i64::from(area.x)), single(i64::from(area.y)));
        let inverse = if w == 0.0 { 0.0 } else { 1.0 / w };
        Place {
            x: (x * (wide - 1.0 / 256.0)) * inverse + ((left + wide) + BIAS),
            y: (y * -(high - 1.0 / 256.0)) * inverse + ((whole(height) - (bottom + high)) + BIAS),
        }
    }

    /// 切った端の点を、窓 `area` の中に止めたもの。
    ///
    /// # 契約
    /// - 後: 右と下の辺の上か外は、辺から 1/256 だけ内側 @test(places_are_biased)
    ///
    /// 篩型で絞らない: どの点でも
    #[must_use]
    #[flux_rs::spec(fn(Self, Area, u32) -> Place)]
    pub fn inside(self, area: Area, height: u32) -> Place {
        let whole = |value: u32| single(i64::from(value));
        let left = single(i64::from(area.x)) + BIAS;
        let low = (whole(height) - single(i64::from(area.y))) + BIAS;
        let hold = |at: f32, from: f32, to: f32| if from > at { from } else if at >= to { to - 1.0 / 256.0 } else { at };
        Place { x: hold(self.x, left, left + whole(area.width)), y: hold(self.y, low - whole(area.height), low) }
    }
}

/// 三角形の角 `corners` を、窓の場所で塗る順 (上の行から) に並べたもの。
///
/// # 契約
/// - 後: 三つの角を並べ替えたもの。同じ行の角は測った順 @test(corners_are_sorted_by_row) @kani(gl_shape_sorted)
///
/// 篩型で絞らない: どの値でも
#[must_use]
#[flux_rs::spec(fn<T>([(T, Place); 3]) -> [(T, Place); 3])]
pub fn by_row<T>([a, b, c]: [(T, Place); 3]) -> [(T, Place); 3] {
    let (p, q, r) = (a.1.y, b.1.y, c.1.y);
    if p < q {
        if q < r {
            [a, b, c]
        } else if p < r {
            [a, c, b]
        } else {
            [c, a, b]
        }
    } else if q < r {
        if p < r { [b, a, c] } else { [b, c, a] }
    } else {
        [c, b, a]
    }
}

/// 三角形の辺の式。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Side {
    /// 横の係数。
    across: f32,
    /// 縦の係数。
    down: f32,
    /// 定数。
    rest: f32,
    /// 三つ目の角で正か。
    positive: bool,
}

impl Side {
    /// 角 `p` と `q` を通り、角 `r` の側を内側とする辺。
    ///
    /// # 契約
    /// - 後: 上の (同じなら左の) 角から計算した単精度の式 @test(samples_inside_are_counted)
    fn new(p: Place, q: Place, r: Place) -> Side {
        let (p, q) = if (p.y, p.x) <= (q.y, q.x) { (p, q) } else { (q, p) };
        let (dy, dx) = (q.y - p.y, q.x - p.x);
        let (across, down, rest) = (-dy, dx, dy * p.x - dx * p.y);
        Side { across, down, rest, positive: (across * r.x + down * r.y) + rest > 0.0 }
    }

    /// 点 (x, y) が内側か。
    ///
    /// # 契約
    /// - 後: 三つ目の角と同じ側なら真 @test(samples_inside_are_counted)
    ///
    /// 篩型で絞らない: どの点でも
    #[flux_rs::spec(fn(&Self, f32, f32) -> bool)]
    fn holds(&self, x: f32, y: f32) -> bool {
        ((self.across * x + self.down * y) + self.rest > 0.0) == self.positive
    }
}

/// 滑らかな三角形の画素。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    /// 列。
    pub x: u32,
    /// 上からの行。
    pub down: u32,
    /// 掛かっている割合。
    pub cover: f32,
    /// 色を取る点。
    pub at: [f32; 2],
}

/// 二つの角の座標の、小さい方と大きい方。
///
/// # 契約
/// - 後: 三つの値の最も小さい値と最も大きい値 @test(samples_inside_are_counted)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn([f32; 3]) -> (f32, f32))]
const fn ends([a, b, c]: [f32; 3]) -> (f32, f32) {
    (a.min(b).min(c), a.max(b).max(c))
}

/// 三角形 `places` の、範囲 `bounds` (行は上から) の中の画素を `each` に渡す。画素は一辺 `side` に分けて数える。
///
/// # 契約
/// - 後: 標本が一つでも内側にある画素。割合は内側の標本の数、色を取る点は内側の標本を囲む箱の中央。1/8 に切り捨てた角の面積が 0 なら無い @test(samples_inside_are_counted)
///
/// 篩型で絞らない: 一辺は 4 か 8
#[flux_rs::spec(fn([Place; 3], u8, Bounds, _))]
pub fn patches(places: [Place; 3], side: u8, bounds: Bounds, mut each: impl FnMut(&Patch)) {
    let [p, q, r] = places;
    let [a, b, c] = places.map(|place| [place.x, place.y].map(|at| (at * 8.0).trunc() / 8.0));
    if flat(a, b, c) {
        return;
    }
    let sides = [Side::new(p, q, r), Side::new(q, r, p), Side::new(r, p, q)];
    let step = 1.0 / f32::from(side);
    let first = 0.5 * step - 0.5;
    let share = 1.0 / (f32::from(side) * f32::from(side));
    let range = |values: [f32; 3], low: u32, high: u32| {
        let ((from, to), seen) = (ends(values), biased(low, high));
        cut(from).saturating_sub(1).max(seen.start)..cut(to).saturating_add(2).min(seen.end)
    };
    for y in range([p.y, q.y, r.y], bounds.bottom, bounds.top) {
        for x in range([p.x, q.x, r.x], bounds.left, bounds.right) {
            let center = [single(x) + 0.5, single(y) + 0.5];
            let [center_x, center_y] = center;
            let (mut hits, mut low, mut high) = (0u8, [f32::MAX; 2], [-1.0f32; 2]);
            let mut across = center_x + first;
            for _ in 0..side {
                let mut down = center_y + first;
                for _ in 0..side {
                    if sides.iter().all(|edge| edge.holds(across, down)) {
                        hits = hits.saturating_add(1);
                        let ([left, top], [right, bottom]) = (low, high);
                        low = [left.min(across), top.min(down)];
                        high = [right.max(across), bottom.max(down)];
                    }
                    down += step;
                }
                across += step;
            }
            if let (1.., Some(x), Some(down)) = (hits, unbiased(x), unbiased(y)) {
                let whole = hits == side.saturating_mul(side);
                let ([left, top], [right, bottom]) = (low, high);
                each(&Patch { x, down, cover: if whole { 1.0 } else { f32::from(hits) * share }, at: if whole { center } else { [f32::midpoint(left, right), f32::midpoint(top, bottom)] } });
            }
        }
    }
}

/// 三つの点が一直線か。
///
/// # 契約
/// - 後: 単精度で計算した面積が 0 なら真 @test(samples_inside_are_counted)
///
/// 篩型で絞らない: どの点でも
#[must_use]
#[flux_rs::spec(fn([f32; 2], [f32; 2], [f32; 2]) -> bool)]
pub const fn flat([ax, ay]: [f32; 2], [bx, by]: [f32; 2], [cx, cy]: [f32; 2]) -> bool {
    (ax - cx) * (by - cy) - (ay - cy) * (bx - cx) == 0.0
}

/// 三角形の角で決まる値の平面。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// 横の傾き。
    across: f32,
    /// 縦の傾き。
    down: f32,
    /// 定数。
    rest: f32,
}

impl Level {
    /// 角 `places` で値 `values` を取る平面。
    ///
    /// # 契約
    /// - 後: 単精度の外積から作った式 @test(levels_pass_through_the_corners)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    #[flux_rs::spec(fn([Place; 3], [f32; 3]) -> Level)]
    pub fn new([a, b, c]: [Place; 3], [p, q, r]: [f32; 3]) -> Level {
        let ([x1, y1, z1], [x2, y2, z2]) = ([b.x - a.x, b.y - a.y, q - p], [c.x - a.x, c.y - a.y, r - p]);
        let (nx, ny, nz) = (y1 * z2 - z1 * y2, z1 * x2 - x1 * z2, x1 * y2 - y1 * x2);
        Level { across: nx / nz, down: ny / nz, rest: -(((a.y * ny + a.x * nx) + p * nz) / nz) }
    }

    /// 点 `at` の値。
    ///
    /// # 契約
    /// - 後: 式の単精度の値 @test(levels_pass_through_the_corners)
    ///
    /// 篩型で絞らない: どの点でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f32; 2]) -> f32)]
    pub const fn at(&self, [x, y]: [f32; 2]) -> f32 {
        -((self.across * x + self.down * y) + self.rest)
    }
}

/// 番号の形式で、番号 `index` の下 4 ビットを掛かっている割合 `cover` にしたもの。
///
/// # 契約
/// - 後: 番号の下 4 ビットを、15 倍して丸めた割合に替えた番号 @test(covers_go_into_the_low_bits_of_the_index)
///
/// 篩型で絞らない: どの番号でも
#[must_use]
#[flux_rs::spec(fn(f32, f32) -> f32)]
pub fn covered_index(index: f32, cover: f32) -> f32 {
    single(cut(index) & !15 | cut(cover * 15.0 + 0.5))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{BIAS, Level, Place, biased, by_row, covered_index, patches, single, unbiased};
    use crate::frame::Bounds;
    use crate::state::Area;

    const AREA: Area = Area { x: 0, y: 0, width: 8, height: 8 };

    fn at(x: f32, y: f32) -> Place {
        Place { x: BIAS + x, y: BIAS + y }
    }

    #[test]
    fn places_are_biased() {
        assert_eq!(Place::new([0.0, 0.0, 0.0, 1.0], AREA, 8), at(4.0, 4.0));
        assert_eq!(Place::new([2.0, 2.0, 0.0, 2.0], AREA, 10), at(8.0 - 1.0 / 256.0, 2.0 + 1.0 / 256.0));
        assert_eq!(at(-1.0, 8.0).inside(AREA, 8), at(0.0, 8.0 - 1.0 / 256.0));
        assert_eq!((unbiased(40_963), unbiased(5), biased(1, 3), single(-3), super::cut(-2.5)), (Some(3), None, 40_961..40_963, -3.0, -2));
    }

    #[test]
    fn corners_are_sorted_by_row() {
        let sorted = |[a, b, c]: [f32; 3]| by_row([(0, at(0.0, a)), (1, at(0.0, b)), (2, at(0.0, c))]).map(|(corner, _)| corner);
        assert_eq!([sorted([0.0, 1.0, 2.0]), sorted([0.0, 2.0, 1.0]), sorted([1.0, 2.0, 0.0])], [[0, 1, 2], [0, 2, 1], [2, 0, 1]]);
        assert_eq!([sorted([1.0, 0.0, 2.0]), sorted([2.0, 0.0, 1.0]), sorted([2.0, 1.0, 0.0])], [[1, 0, 2], [1, 2, 0], [2, 1, 0]]);
    }

    #[test]
    fn samples_inside_are_counted() {
        let whole = Bounds { left: 0, right: 8, bottom: 0, top: 8 };
        let mut seen = Vec::new();
        patches([at(0.0, 0.0), at(2.0, 0.0), at(0.0, 2.0)], 4, whole, |patch| seen.push((patch.x, patch.down, patch.cover)));
        assert_eq!(seen.iter().map(|(x, down, _)| (*x, *down)).collect::<Vec<_>>(), [(0, 0), (1, 0), (0, 1)]);
        assert_eq!(seen.first(), Some(&(0, 0, 1.0)));
        // 斜めの辺の画素は、辺の上の標本の分だけ半分より多いか少ない。
        assert!(seen.iter().skip(1).all(|(_, _, cover)| [6.0 / 16.0, 10.0 / 16.0].contains(cover)));
        let mut none = 0;
        patches([at(0.0, 0.0), at(2.0, 0.0), at(4.0, 0.05)], 8, whole, |_| none += 1);
        patches([at(0.0, 0.0), at(2.0, 0.0), at(0.0, 2.0)], 8, Bounds { left: 3, ..whole }, |_| none += 1);
        assert_eq!(none, 0);
    }

    #[test]
    fn levels_pass_through_the_corners() {
        let level = Level::new([at(0.0, 0.0), at(4.0, 0.0), at(0.0, 4.0)], [0.0, 64.0, 128.0]);
        assert_eq!([level.at([BIAS, BIAS]), level.at([BIAS + 2.0, BIAS + 1.0])], [0.0, 64.0]);
    }

    #[test]
    fn covers_go_into_the_low_bits_of_the_index() {
        assert_eq!([covered_index(200.0, 0.5), covered_index(17.5, 1.0)], [200.0, 31.0]);
    }
}
