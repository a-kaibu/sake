//! 三角形の画素と、奥行きと色の平面 (kikizake の opengl の tri-*・zinterp-*・smooth-*・poly-offset-*、Windows 実機)。

use sake_geom::Point;
use core::num::TryFromIntError;
use crate::format::Depth;
use crate::frame::{Bounds, stored_depth};
use crate::number::{index_word, narrow, real, whole, word};
use crate::shape::grid::{Spot, Sub, divided, pixels};

mod rows;

pub(super) use rows::{Row, Rows};
pub use rows::Ties;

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
pub(super) struct Ordered {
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
    pub(super) fn new([a, b, c]: [Post; 3]) -> Ordered {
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
    const fn turn(&self) -> i64 {
        let (top, middle, bottom) = (self.top.spot, self.middle.spot, self.bottom.spot);
        middle.x.past(top.x).saturating_mul(bottom.y.past(top.y)).saturating_sub(bottom.x.past(top.x).saturating_mul(middle.y.past(top.y)))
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
    #[must_use]
    pub fn new(posts: [Post; 3]) -> Tilt {
        Tilt::of(&Ordered::new(posts))
    }

    /// 並べた三角形 `shape` の奥行きの傾き。
    ///
    /// # 契約
    /// - 後: [`Tilt::new`] と同じ @test(depths_walk_down_the_left_edge)
    pub(super) fn of(shape: &Ordered) -> Tilt {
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

/// 画素の中心の奥行きを、三角形の平面から直に求めるもの。
#[derive(Clone, Copy, Debug)]
struct Level {
    /// 一つ目の角の位置。
    base: [f64; 2],
    /// 一つ目の角の奥行きと、ずれ。
    start: f64,
    /// 右と上へ 1/256 画素の変わり方。
    tilt: [f64; 2],
}

impl Level {
    /// 三角形 `posts` の、塗り方 `slant` のもの。
    fn new(posts: [Post; 3], slant: Slant) -> Level {
        let [a, b, c] = posts.map(|post| [real(post.spot.x.0), real(post.spot.y.0), f64::from(post.depth)]);
        let ([x0, y0, z0], [x1, y1, z1], [x2, y2, z2]) = (a, b, c);
        let (bx, by, cx, cy) = (x1 - x0, y1 - y0, x2 - x0, y2 - y0);
        let area = bx * cy - cx * by;
        let tilt = [((z1 - z0) * cy - (z2 - z0) * by) / area, (bx * (z2 - z0) - cx * (z1 - z0)) / area];
        Level { base: [x0, y0], start: z0 + f64::from(slant.lift.of(Tilt::new(posts))), tilt }
    }

    /// 画素 (x, y) の中心の奥行き。
    fn at(&self, x: u32, y: u32) -> f32 {
        let ([left, bottom], [across, up]) = (self.base, self.tilt);
        let (x, y) = (f64::from(x) * 256.0 + 128.0 - left, f64::from(y) * 256.0 + 128.0 - bottom);
        narrow(self.start + x * across + y * up)
    }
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
    fn fixed(&self, value: f32) -> u32 {
        fixed(value, self.slant.bits)
    }

    /// 行 `row` の最初の列の値。
    ///
    /// # 契約
    /// - 後: 辺の初めの行は上の角から単精度で計算し、続く行は前の行に整数で足したもの @test(depths_walk_down_the_left_edge)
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
#[must_use]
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
#[must_use]
pub const fn low(value: i64) -> u32 {
    word(value.cast_unsigned() & 0xffff_ffff)
}

/// 整数の範囲 `first..end` の、`left..right` に入る部分。
///
/// # 契約
/// - 後: 重なりだけの範囲 @test(centers_right_of_the_left_edge_are_drawn) @kani(gl_shape_held)
#[must_use]
pub fn held(core::ops::Range { start: first, end }: core::ops::Range<i64>, core::ops::Range { start: left, end: right }: core::ops::Range<u32>) -> core::ops::Range<u32> {
    let start = match u32::try_from(first) {
            Ok(first) => first.max(left),
            Err(TryFromIntError { .. }) => if first < 0 { left } else { right },
        };
    let end = match u32::try_from(end) {
            Ok(end) => end.min(right),
            Err(TryFromIntError { .. }) => if end < 0 { left } else { right },
        };
    start..end
}

/// 三角形 `posts` の、範囲 `bounds` の中の画素 (列、行、変わる奥行きの面の値) を `each` に渡す。
///
/// # 契約
/// - 後: 中心が中にある画素 (辺の上は `ties` が決める) を、上の行から左から @test(centers_right_of_the_left_edge_are_drawn) @test(depths_walk_down_the_left_edge)
pub(crate) fn triangle(posts: [Post; 3], (bounds, ties): (Bounds, Ties), slant: Option<Slant>, mut each: impl FnMut(u32, u32, Option<u64>)) {
    let shape = Ordered::new(posts);
    // ドライバーは画素の中心の奥行きを平面から直に求める。GDI Generic は左の辺に沿って固定小数点で歩く。
    let direct = (ties != Ties::Generic).then_some(slant).flatten().map(|slant| (Level::new(posts, slant), slant.bits));
    let mut walk = slant.filter(|_| ties == Ties::Generic).map(|slant| Walk { slant, tilt: Tilt::of(&shape), held: None });
    let Some(mut rows) = Rows::new(&shape, ties) else { return };
    while let Some(row) = rows.advance() {
        let depth = walk.as_mut().map(|walk| (walk.enter(&row), walk.fixed(walk.tilt.across), walk.slant.bits));
        for y in held(row.y..row.y.saturating_add(1), bounds.bottom..bounds.top) {
            for x in held(row.first..row.end, bounds.left..bounds.right) {
                let walked = depth.map(|(value, across, bits)| stored_depth(value.wrapping_add(across.wrapping_mul(low(i64::from(x).saturating_sub(row.first)))), bits));
                let level = direct.as_ref().map(|(level, bits)| stored_depth(fixed(level.at(x, y), *bits), *bits));
                each(x, y, walked.or(level));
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
    #[must_use]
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
    #[must_use]
    pub fn at(&self, Point { x, y }: Point<u32>) -> [f32; 4] {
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
mod tests;
