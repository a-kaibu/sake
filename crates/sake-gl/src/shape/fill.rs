//! 三角形の画素と、奥行きと色の平面 (kikizake の opengl の tri-*・zinterp-*・smooth-*・poly-offset-*、Windows 実機)。

use crate::format::Depth;
use crate::frame::{Bounds, stored_depth};
use crate::number::{index_word, narrow, real, whole};
use crate::shape::grid::{Spot, Sub, divided, pixels};

/// 1/256 画素を分ける数の、2 の何乗か。辺は 2 の -22 乗画素の刻みで歩く。
const FINE: u32 = 14;

/// 三角形の角。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    /// 格子の点。
    pub spot: Spot,
    /// 窓の奥行き。
    pub depth: f32,
}

/// 上の角・中の角・下の角の順にした三角形。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ordered {
    /// 最も上 (同じ高さなら先のもの)。
    top: Post,
    /// 残り。
    middle: Post,
    /// 最も下 (同じ高さなら先のもの)。
    bottom: Post,
}

impl Ordered {
    /// 角 `posts` を並べ替える。
    ///
    /// # 契約
    /// - 後: 上は最も上で先の角、下は残りの最も下で先の角 @test(depths_walk_down_the_left_edge)
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn([Post; 3]) -> Ordered)]
    fn new([a, b, c]: [Post; 3]) -> Ordered {
        let height = |post: &Post| post.spot.y;
        let (top, first, second) = if height(&a) >= height(&b) && height(&a) >= height(&c) {
            (a, b, c)
        } else if height(&b) >= height(&c) {
            (b, a, c)
        } else {
            (c, a, b)
        };
        if height(&first) <= height(&second) { Ordered { top, middle: second, bottom: first } } else { Ordered { top, middle: first, bottom: second } }
    }

    /// 面積の 2 倍 (1/65536 画素)。
    ///
    /// # 契約
    /// - 後: 中の角が左にあれば正、右なら負、一直線なら 0 @test(centers_right_of_the_left_edge_are_drawn)
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&Self) -> i64)]
    const fn turn(&self) -> i64 {
        let (top, middle, bottom) = (self.top.spot, self.middle.spot, self.bottom.spot);
        middle.x.past(top.x).saturating_mul(bottom.y.past(top.y)).saturating_sub(bottom.x.past(top.x).saturating_mul(middle.y.past(top.y)))
    }
}

/// 上から下へ歩く辺。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    /// 上の端。
    upper: Post,
    /// 下の端の高さ。
    low: Sub,
    /// 一行下がるごとの横の動き (2 の -22 乗画素)。
    step: i64,
    /// 上の端より下の、最初の行の中心。
    first: Sub,
    /// そこでの横。
    start: i64,
}

impl Edge {
    /// 角 `upper` から、それより低い角 `lower` への辺。
    ///
    /// # 契約
    /// - 拒む: 同じ高さなら `None`
    /// - 後: 傾きは単精度の割り算を 2 の -22 乗画素に、最初の行での横は 1/256 画素に丸めたもの (ちょうど半分は偶数) @test(centers_right_of_the_left_edge_are_drawn)
    fn new(upper: Post, lower: Post) -> Option<Edge> {
        let (from, to) = (upper.spot, lower.spot);
        if from.y <= to.y {
            return None;
        }
        let slope = narrow(real(to.x.past(from.x))) / narrow(real(from.y.past(to.y)));
        let step = whole((f64::from(slope) * 4_194_304.0).round_ties_even());
        let first = under(from.y);
        let moved = from.y.past(first).saturating_mul(step.saturating_neg()) >> 8;
        let fine = (from.x.0 << FINE).saturating_sub(moved);
        Some(Edge { upper, low: to.y, step, first, start: divided(fine, 1 << FINE) << FINE })
    }

    /// 高さ `y` の行での横。
    ///
    /// # 契約
    /// - 後: 2 の -22 乗画素の横 @test(centers_right_of_the_left_edge_are_drawn)
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&Self, Sub) -> i64)]
    const fn at(&self, y: Sub) -> i64 {
        self.start.saturating_add((self.first.past(y) >> 8).saturating_mul(self.step))
    }
}

/// 高さ `y` より下の、最初の行の中心。
///
/// # 契約
/// - 後: `y` にある中心は含まない @test(centers_right_of_the_left_edge_are_drawn)
const fn under(y: Sub) -> Sub {
    Sub::center(y.0.saturating_sub(129) >> 8)
}

/// 横 `at` (2 の -22 乗画素) より右の、最初の列。
///
/// # 契約
/// - 後: 中心が `at` にある列は含まない @test(centers_right_of_the_left_edge_are_drawn)
///
/// 篩型で絞らない: どの横でも
#[flux_rs::spec(fn(i64) -> i64)]
const fn column(at: i64) -> i64 {
    ((at >> FINE).saturating_sub(128) >> 8).saturating_add(1)
}

/// 三角形の一行。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    /// 行 (下から)。
    y: i64,
    /// 最初の列。
    first: i64,
    /// 最後の列の次。
    end: i64,
    /// 左の辺。
    left: Edge,
}

/// 三角形の行を上から並べたもの。
#[derive(Debug)]
struct Rows {
    /// 上から下への辺。
    long: Edge,
    /// 中の角を通る二つの辺。
    short: [Option<Edge>; 2],
    /// 中の角が左か。
    left: bool,
    /// 次の行の中心。
    next: Sub,
}

impl Rows {
    /// 三角形 `shape` の行。
    ///
    /// # 契約
    /// - 拒む: 面積が 0 なら `None`
    /// - 後: 上の角より下の、最初の行から始まる @test(centers_right_of_the_left_edge_are_drawn)
    fn new(shape: &Ordered) -> Option<Rows> {
        let turn = shape.turn();
        if turn == 0 {
            return None;
        }
        let long = Edge::new(shape.top, shape.bottom)?;
        Some(Rows { long, short: [Edge::new(shape.top, shape.middle), Edge::new(shape.middle, shape.bottom)], left: turn > 0, next: long.first })
    }

    /// 次の行。
    ///
    /// # 契約
    /// - 拒む: 下の角を過ぎたら `None`
    /// - 後: 下の角までの行を一つずつ。列は、左の辺より右で、右の辺までに中心のあるもの @test(centers_right_of_the_left_edge_are_drawn)
    /// - 変える: self
    fn advance(&mut self) -> Option<Row> {
        let y = self.next;
        if y < self.long.low {
            return None;
        }
        self.next = Sub(y.0.saturating_sub(256));
        let short = self.short.into_iter().flatten().find(|edge| edge.low <= y && y < edge.upper.spot.y)?;
        let (left, right) = if self.left { (short, self.long) } else { (self.long, short) };
        Some(Row { y: y.pixel(), first: column(left.at(y)), end: column(right.at(y)), left })
    }
}

/// 一画素ごとの奥行きの変わり方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    /// 右へ一画素。
    pub across: f32,
    /// 上へ一画素。
    pub up: f32,
}

impl Tilt {
    /// 三角形 `posts` の奥行きの傾き。
    ///
    /// # 契約
    /// - 後: 下の角から上と中の角への辺で、単精度で計算した傾き。全ての角が同じ高さなら 0 @test(depths_walk_down_the_left_edge)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    #[flux_rs::spec(fn([Post; 3]) -> Tilt)]
    pub fn new(posts: [Post; 3]) -> Tilt {
        Tilt::of(&Ordered::new(posts))
    }

    /// 並べた三角形 `shape` の奥行きの傾き。
    ///
    /// # 契約
    /// - 後: [`Tilt::new`] と同じ @test(depths_walk_down_the_left_edge)
    fn of(shape: &Ordered) -> Tilt {
        let Ordered { top, middle, bottom } = *shape;
        if top.spot.y == bottom.spot.y {
            return Tilt { across: 0.0, up: 0.0 };
        }
        let from = |post: Post| {
            let (at, base) = (post.spot, bottom.spot);
            [pixels(at.x.0) - pixels(base.x.0), pixels(at.y.0) - pixels(base.y.0), post.depth - bottom.depth]
        };
        let ([x1, y1, z1], [x2, y2, z2]) = (from(top), from(middle));
        let inverse = 1.0 / (x1 * y2 - x2 * y1);
        Tilt { across: z1 * (y2 * inverse) - z2 * (y1 * inverse), up: z2 * (x1 * inverse) - z1 * (x2 * inverse) }
    }
}

/// 奥行きのずれ (glPolygonOffset)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lift {
    /// 傾きに掛ける数。
    pub factor: f32,
    /// 足す窓の奥行き。
    pub units: f32,
}

impl Lift {
    /// ずれが無い。
    pub const NONE: Lift = Lift { factor: 0.0, units: 0.0 };

    /// 傾き `tilt` の多角形のずれ。
    ///
    /// # 契約
    /// - 後: 大きい方の傾きに係数を掛けて、定数を足したもの @test(depths_walk_down_the_left_edge)
    #[must_use]
    pub const fn of(self, tilt: Tilt) -> f32 {
        tilt.across.abs().max(tilt.up.abs()) * self.factor + self.units
    }
}

/// 変わる奥行きの塗り方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slant {
    /// 奥行きの面のビット。
    pub bits: Depth,
    /// ずれ。
    pub lift: Lift,
}

/// 前の行の最初の列。
#[derive(Clone, Copy, Debug)]
struct Held {
    /// 左の辺の上の端の高さ。
    from: Sub,
    /// 列。
    column: i64,
    /// そこでの値。
    value: u32,
}

/// 奥行きを、左の辺に沿って固定小数点で歩くもの。
#[derive(Clone, Copy, Debug)]
struct Walk {
    /// 塗り方。
    slant: Slant,
    /// 傾き。
    tilt: Tilt,
    /// 前の行。
    held: Option<Held>,
}

impl Walk {
    /// 奥行きの面の固定小数点にした `value`。
    ///
    /// # 契約
    /// - 後: 切り捨てた整数の下位 32 ビット。範囲の外は 0x80000000 @test(depths_walk_down_the_left_edge)
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&Self, f32) -> u32)]
    fn fixed(&self, value: f32) -> u32 {
        fixed(value, self.slant.bits)
    }

    /// 行 `row` の最初の列の値。
    ///
    /// # 契約
    /// - 後: 辺の初めの行は上の角から単精度で計算し、続く行は前の行に整数で足したもの @test(depths_walk_down_the_left_edge)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    #[flux_rs::spec(fn(&mut Self, &Row) -> u32)]
    fn enter(&mut self, row: &Row) -> u32 {
        let (Tilt { across, up }, upper) = (self.tilt, row.left.upper);
        let value = if let Some(held) = self.held.filter(|held| held.from == upper.spot.y) {
            let whole = row.left.step / 4_194_304;
            let outer = self.fixed(-up + across * narrow(real(whole)));
            held.value.wrapping_add(outer).wrapping_add(self.fixed(across).wrapping_mul(low(row.first.saturating_sub(held.column).saturating_sub(whole))))
        } else {
            let right = pixels(Sub::center(row.first).past(upper.spot.x));
            let above = pixels(Sub::center(row.y).past(upper.spot.y));
            self.fixed((across * right + upper.depth) + (up * above + self.slant.lift.of(self.tilt)))
        };
        self.held = Some(Held { from: upper.spot.y, column: row.first, value });
        value
    }
}

/// ビット `bits` の奥行きの面の固定小数点にした、窓の奥行き `value`。
///
/// # 契約
/// - 後: 切り捨てた整数の下位 32 ビット。範囲の外は 0x80000000 @test(depths_walk_down_the_left_edge)
///
/// 篩型で絞らない: どの値でも
#[must_use]
#[flux_rs::spec(fn(f32, Depth) -> u32)]
pub fn fixed(value: f32, bits: Depth) -> u32 {
    index_word(f64::from(value) * match bits {
        Depth::Bits32 => 2_147_483_648.0,
        Depth::Bits16 => 32767.0 * 65536.0,
    })
}

/// 整数 `value` の下位 32 ビット。
///
/// # 契約
/// - 後: 上のビットは捨てる @test(depths_walk_down_the_left_edge) @kani(gl_shape_fixed)
///
/// 篩型で絞らない: どの整数でも
#[must_use]
#[flux_rs::spec(fn(i64) -> u32)]
pub const fn low(value: i64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 整数の範囲 `first..end` の、`left..right` に入る部分。
///
/// # 契約
/// - 後: 重なりだけの範囲 @test(centers_right_of_the_left_edge_are_drawn) @kani(gl_shape_held)
///
/// 篩型で絞らない: どの範囲でも
#[must_use]
#[flux_rs::spec(fn(i64, i64, u32, u32) -> core::ops::Range<u32>)]
pub fn held(first: i64, end: i64, left: u32, right: u32) -> core::ops::Range<u32> {
    let start = u32::try_from(first).map_or_else(|_| if first < 0 { left } else { right }, |first| first.max(left));
    let end = u32::try_from(end).map_or_else(|_| if end < 0 { left } else { right }, |end| end.min(right));
    start..end
}

/// 三角形 `posts` の、範囲 `bounds` の中の画素 (列、行、変わる奥行きの面の値) を `each` に渡す。
///
/// # 契約
/// - 後: 左の辺より右で右の辺までに中心のある画素を、上の行から左から @test(centers_right_of_the_left_edge_are_drawn) @test(depths_walk_down_the_left_edge)
///
/// 篩型で絞らない: 角はどこにあってもよい
#[flux_rs::spec(fn([Post; 3], Bounds, Option<Slant>, _))]
pub fn triangle(posts: [Post; 3], bounds: Bounds, slant: Option<Slant>, mut each: impl FnMut(u32, u32, Option<u64>)) {
    let shape = Ordered::new(posts);
    let mut walk = slant.map(|slant| Walk { slant, tilt: Tilt::of(&shape), held: None });
    let Some(mut rows) = Rows::new(&shape) else { return };
    while let Some(row) = rows.advance() {
        let depth = walk.as_mut().map(|walk| (walk.enter(&row), walk.fixed(walk.tilt.across), walk.slant.bits));
        for y in held(row.y, row.y.saturating_add(1), bounds.bottom, bounds.top) {
            for x in held(row.first, row.end, bounds.left, bounds.right) {
                each(x, y, depth.map(|(value, across, bits)| stored_depth(value.wrapping_add(across.wrapping_mul(low(i64::from(x).saturating_sub(row.first)))), bits)));
            }
        }
    }
}

/// 三角形の上の、色の平面。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    /// 一つ目の角。
    base: [f64; 2],
    /// 一つ目の角から、二つ目と三つ目の角まで。
    sides: [[f64; 2]; 2],
    /// 一つ目の角の値と、二つ目と三つ目の角までの違い。
    values: [[f64; 4]; 3],
}

impl Sheet {
    /// 角 `spots` で値 `values` を取る平面。
    ///
    /// # 契約
    /// - 後: 角の中心では、その角の値 @test(planes_pass_through_the_corners)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    #[flux_rs::spec(fn([Spot; 3], [[f32; 4]; 3]) -> Sheet)]
    pub fn new(spots: [Spot; 3], [first, second, third]: [[f32; 4]; 3]) -> Sheet {
        let [a, b, c] = spots.map(|spot| [real(spot.x.0), real(spot.y.0)]);
        let from = |[x, y]: [f64; 2]| {
            let [left, bottom] = a;
            [x - left, y - bottom]
        };
        let first = first.map(f64::from);
        let past = |values: [f32; 4]| {
            let ([a, b, c, d], [e, f, g, h]) = (values.map(f64::from), first);
            [a - e, b - f, c - g, d - h]
        };
        Sheet { base: a, sides: [from(b), from(c)], values: [first, past(second), past(third)] }
    }

    /// 画素 (x, y) の中心での値。
    ///
    /// # 契約
    /// - 後: 倍精度で計算した値の、単精度の値 @test(planes_pass_through_the_corners)
    ///
    /// 篩型で絞らない: どの画素でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32, u32) -> [f32; 4])]
    pub fn at(&self, x: u32, y: u32) -> [f32; 4] {
        let ([left, bottom], [[bx, by], [cx, cy]]) = (self.base, self.sides);
        let (x, y) = (f64::from(x) * 256.0 + 128.0 - left, f64::from(y) * 256.0 + 128.0 - bottom);
        let area = bx * cy - cx * by;
        let (second, third) = ((x * cy - cx * y) / area, (bx * y - x * by) / area);
        let [[r, g, b, a], [r1, g1, b1, a1], [r2, g2, b2, a2]] = self.values;
        [r + r1 * second + r2 * third, g + g1 * second + g2 * third, b + b1 * second + b2 * third, a + a1 * second + a2 * third].map(narrow)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{Lift, Post, Sheet, Slant, Tilt, fixed, held, low, triangle};
    use crate::format::Depth;
    use crate::frame::Bounds;
    use crate::shape::grid::{Spot, Sub};

    const WHOLE: Bounds = Bounds { left: 0, right: 8, bottom: 0, top: 8 };

    fn post(x: i64, y: i64, depth: f32) -> Post {
        Post { spot: Spot { x: Sub(x), y: Sub(y) }, depth }
    }

    fn drawn(posts: [Post; 3], bounds: Bounds) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        triangle(posts, bounds, None, |x, y, _| out.push((x, y)));
        out
    }

    #[test]
    fn centers_right_of_the_left_edge_are_drawn() {
        // 左の辺の上の中心は描かず、右の辺の上の中心は描く。下の辺の上は描き、上の辺の上は描かない。
        let (a, b, c, d) = (post(128, 128, 0.0), post(640, 128, 0.0), post(640, 640, 0.0), post(128, 640, 0.0));
        assert_eq!([drawn([a, b, c], WHOLE), drawn([a, c, d], WHOLE)].concat(), [(2, 1), (1, 0), (2, 0), (1, 1)]);
        assert_eq!(drawn([c, b, a], WHOLE), drawn([a, b, c], WHOLE));
        assert_eq!(drawn([a, b, c], Bounds { left: 2, right: 3, bottom: 0, top: 1 }), [(2, 0)]);
        assert!(drawn([a, b, post(900, 128, 0.0)], WHOLE).is_empty());
        assert_eq!((held(-3, 2, 0, 8), held(1 << 40, 1 << 41, 0, 8), held(3, 1 << 40, 0, 8)), (0..2, 8..8, 3..8));
    }

    #[test]
    fn depths_walk_down_the_left_edge() {
        let posts = [post(0, 0, 0.0), post(1024, 0, 0.5), post(0, 1024, 0.0)];
        assert_eq!(Tilt::new(posts), Tilt { across: 0.125, up: 0.0 });
        assert_eq!(Tilt::new([post(0, 0, 0.0), post(9, 0, 1.0), post(4, 0, 0.0)]), Tilt { across: 0.0, up: 0.0 });
        let mut depths = Vec::new();
        let lift = Lift { factor: 1.0, units: 0.0 };
        triangle(posts, WHOLE, Some(Slant { bits: Depth::Bits32, lift }), |x, y, depth| depths.push((x, y, depth.unwrap() >> 24)));
        // 半画素の 1/16 に、ずれの 1/8 を足す。
        assert_eq!(depths.iter().filter(|(_, y, _)| *y == 0).count(), 4);
        assert!(depths.iter().all(|(x, _, depth)| *depth == 0x30 + u64::from(*x) * 0x20));
        assert_eq!((fixed(1.0, Depth::Bits32), fixed(1.0, Depth::Bits16), fixed(-0.5, Depth::Bits32)), (0x8000_0000, 0x7fff_0000, 0xc000_0000));
        assert_eq!((low(-1), low(1 << 32), lift.of(Tilt { across: -2.0, up: 1.0 })), (u32::MAX, 0, 2.0));
    }

    #[test]
    fn planes_pass_through_the_corners() {
        let spot = |x, y| Spot { x: Sub::center(x), y: Sub::center(y) };
        let sheet = Sheet::new([spot(0, 0), spot(4, 0), spot(0, 2)], [[0.0; 4], [1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]]);
        assert_eq!([sheet.at(0, 0), sheet.at(4, 0), sheet.at(0, 2), sheet.at(1, 1)], [[0.0; 4], [1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.25, 0.5, 0.0, 0.75]]);
    }
}
