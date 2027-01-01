//! 太いペンの先の輪と、線の向きから決まるずれ: 側線・四角いキャップの延長・向きの両側の頂点。
//!
//! 輪は中心について対称で、頂点は (y を下に取った画面で) 上から左、下、右へ回る。7 画素より細いペンは
//! 決まった頂点の表 (Hobby のペン)、他は円のベジェを折れ線にしたもの (kikizake の GDI.PEN.WIDE)。
use std::cmp::Ordering;

use sake_num::{Absent, Clamped, OrAbsent as _};

use super::{Diameter, Pt};
use crate::division::floor_div;
use crate::gdi::bezier;

/// 1 画素から 6 画素までのペンの半分。残りは中心の反対側の点。
const HOBBY: [&[(i32, i32)]; 6] = [
    &[(0, -8), (-8, 0)],
    &[(8, -16), (-8, -16), (-16, 0)],
    &[(8, -24), (-8, -24), (-24, -8), (-24, 8)],
    &[(8, -32), (-8, -32), (-24, -24), (-32, -8), (-32, 8), (-24, 24)],
    &[(8, -40), (-8, -40), (-24, -32), (-32, -24), (-40, -8), (-40, 8), (-32, 24), (-24, 32)],
    &[(8, -48), (-8, -48), (-24, -40), (-40, -24), (-48, -8), (-48, 8), (-40, 24), (-24, 40)],
];

/// 円の四分の一のベジェの制御点の、端からの距離の半径に対する比 4/3 (√2 - 1) を直径に掛けたもの (11 桁の分数)。
const QUARTER: (i128, i128) = (27_614_237_492, 100_000_000_000);

/// 飽和の加算。
pub(super) const fn add(a: i128, b: i128) -> i128 {
    a.saturating_add(b)
}

/// 飽和の減算。
pub(super) const fn sub(a: i128, b: i128) -> i128 {
    a.saturating_sub(b)
}

/// 飽和の乗算。
pub(super) const fn mul(a: i128, b: i128) -> i128 {
    a.saturating_mul(b)
}

/// 点の和。
pub(super) const fn plus(a: Pt, b: Pt) -> Pt {
    (add(a.0, b.0), add(a.1, b.1))
}

/// 中心の反対側の点。
pub(super) const fn opposite(p: Pt) -> Pt {
    (p.0.saturating_neg(), p.1.saturating_neg())
}

/// 外積。
pub(super) const fn cross(a: Pt, b: Pt) -> i128 {
    sub(mul(a.0, b.1), mul(a.1, b.0))
}

/// 内積。
const fn dot(a: Pt, b: Pt) -> i128 {
    add(mul(a.0, b.0), mul(a.1, b.1))
}

/// 線の向きのどちら側か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hand {
    /// 進む向きの左 (y を下に取った画面で、右へ進むなら上)。
    Left,
    /// 進む向きの右。
    Right,
}

/// 太いペンの先の輪。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ring {
    /// 頂点。後ろの半分は前の半分の反対側の点。
    spots: Vec<Pt>,
    /// 表のペンか。
    hobby: bool,
}

impl Ring {
    /// 太さ `width` 画素 (0 は 1 と同じ) のペンの輪。
    ///
    /// # 契約
    /// - 後: 頂点は偶数個で、半周先が反対側の点 @test(rings_are_symmetric_and_convex)
    pub(super) fn new(width: u32) -> Ring {
        let table = usize::try_from(width.max(1).saturating_sub(1)).ok().and_then(|at| HOBBY.get(at));
        let half: Vec<Pt> = match table {
            Some(half) => half.iter().map(|&(x, y)| (i128::from(x), i128::from(y))).collect(),
            None => round_half(mul(i128::from(width), 8), mul(i128::from(width), 8)),
        };
        let spots = half.iter().copied().chain(half.iter().copied().map(opposite)).collect();
        Ring { spots, hobby: table.is_some() }
    }

    /// 横と縦の直径が `across` と `down` (1/16 画素) の楕円のペンの輪。半径は直径の半分を切り上げる。
    ///
    /// # 契約
    /// - 後: 頂点は偶数個で、半周先が反対側の点 @test(oval_rings_are_symmetric_and_convex)
    pub(super) fn oval(Diameter { across, down }: Diameter) -> Ring {
        let radius = |diameter: u32| floor_div(add(i128::from(diameter), 1), 2);
        let half = round_half(radius(across), radius(down));
        let spots = half.iter().copied().chain(half.iter().copied().map(opposite)).collect();
        Ring { spots, hobby: false }
    }

    /// 頂点。
    pub(super) fn spot(&self, index: usize) -> Pt {
        self.spots.get(index).copied().absent(Absent::PastEnd, (0, 0))
    }

    /// 頂点の並び。
    #[cfg(test)]
    pub(super) fn spots(&self) -> impl Iterator<Item = Pt> {
        self.spots.iter().copied()
    }

    /// 頂点の数。
    pub(super) const fn len(&self) -> usize {
        self.spots.len()
    }

    /// `index` から `by` だけ先の頂点の番号。
    pub(super) fn ahead(&self, index: usize, by: usize) -> usize {
        index.saturating_add(by).checked_rem(self.len()).absent(Absent::DividedByZero, 0)
    }

    /// 進む向き `way` の側 `hand` で最も遠い頂点の番号。辺が向きと平行なら、測った決まりで端のどちらかを取る。
    ///
    /// 向きを右向き (真っすぐ縦の辺と、左右の端の頂点に触れる辺では下向き) に揃えて、より先へ進む方。
    pub(super) fn drawn(&self, way: Pt, hand: Hand) -> usize {
        let reach = |spot: Pt| cross(spot, way);
        let farthest = self.spots.iter().copied().map(reach).max().absent(Absent::Empty, 0);
        let tied: Vec<usize> = (0..self.len()).filter(|&index| reach(self.spot(index)) == farthest).collect();
        let steep = way.0 == 0 || tied.iter().any(|&index| self.spot(index).1 == 0);
        let back = if steep { way.1 < 0 } else { way.0 < 0 };
        let along = if back { opposite(way) } else { way };
        let left = tied.into_iter().max_by_key(|&index| dot(self.spot(index), along)).absent(Absent::Empty, 0);
        match hand {
            Hand::Left => left,
            Hand::Right => self.ahead(left, self.len() / 2),
        }
    }

    /// 進む向き `way` の側 `hand` で、縁の接線が向きと平行になる所のすぐ先の頂点の番号。
    ///
    /// 接線の所は、最も遠い頂点とその近い方の隣との間にある。
    pub(super) fn beyond(&self, way: Pt, hand: Hand) -> usize {
        let outward = match hand {
            Hand::Left => (way.1, way.0.saturating_neg()),
            Hand::Right => (way.1.saturating_neg(), way.0),
        };
        let reach = |index: usize| dot(outward, self.spot(index));
        let best = (0..self.len()).max_by_key(|&index| reach(index)).absent(Absent::Empty, 0);
        let (before, after) = (self.ahead(best, self.len().saturating_sub(1)), self.ahead(best, 1));
        if reach(after) > reach(before) { after } else { best }
    }

    /// 半分の輪の最後の頂点か。
    pub(super) fn closes_half(&self, index: usize) -> bool {
        let spot = self.spot(index);
        let widest = self.spots.iter().map(|spot| spot.0.saturating_abs()).max().absent(Absent::Empty, 0);
        spot.0.saturating_abs() == widest && mul(spot.0, spot.1) <= 0
    }

    /// 進む向き `way` の右の平らな側線の、中心からのずれ。
    ///
    /// 縁の接線が向きと平行になる点を、最も遠い頂点と隣の頂点の間で放物線補間し、半画素の格子へ丸める。
    pub(super) fn flat(&self, way: Pt) -> Pt {
        let back = way.0 < 0 || (way.0 == 0 && way.1 < 0);
        let ahead = if back { opposite(way) } else { way };
        let outward = (ahead.1.saturating_neg(), ahead.0);
        let reach = |index: usize| dot(outward, self.spot(index));
        let best = (0..self.len()).rev().max_by_key(|&index| reach(index)).absent(Absent::Empty, 0);
        let (before, after) = (self.ahead(best, self.len().saturating_sub(1)), self.ahead(best, 1));
        let draw = self.spot(best);
        let behind = reach(before) >= reach(after);
        let (near, other) = if behind { (before, after) } else { (after, before) };
        let den = add(sub(reach(best), reach(near)), sub(reach(best), reach(other)));
        let side = if den <= 0 {
            if self.hobby { draw } else { half_grid(draw) }
        } else if self.hobby {
            let den = mul(2, den);
            let share = sub(reach(near), reach(other));
            let between = |from: i128, to: i128, bias: i128| {
                let value = add(mul(from, den), mul(sub(to, from), share));
                round_half_grid(add(value, mul(bias, floor_div(sub(den, 1), 2))), den)
            };
            let near = self.spot(near);
            (between(draw.0, near.0, ahead.1.signum()), between(draw.1, near.1, ahead.0.signum()))
        } else {
            let share = sub(reach(best), reach(near));
// 右の端の頂点の側線は、辺の中ほどを切り上げてから戻る。
            let (tail, head, share) = if behind { (self.spot(before), draw, share) } else { (draw, self.spot(after), share.saturating_neg()) };
            half_grid(edge_side(tail, head, (share, den), i128::from(behind && draw.0 > 0 && draw.1 == 0)))
        };
        if back { opposite(side) } else { side }
    }
}

/// 横の半径 `rx`、縦の半径 `ry` (1/16 画素) の楕円を折れ線にした輪の半分。上の端から左の端を通り、下の端の前まで。
fn round_half(rx: i128, ry: i128) -> Vec<Pt> {
    // 制御点のずれは 1/16 画素へ、左と右の端からは切り捨て、上と下の端からは切り上げる。
    let quarter = |radius: i128| floor_div(mul(mul(radius, 2), QUARTER.0), QUARTER.1);
    let (near, far) = (quarter(ry), add(quarter(rx), 1));
    // 端と端の間の点。
    let between = |curve: [Pt; 4]| {
        let mut spots = bezier::flatten(curve.map(|(x, y)| (i64::clamped(x), i64::clamped(y))));
        spots.pop();
        spots.into_iter().rev().map(|(x, y)| (i128::from(x), i128::from(y)))
    };
    let (left, top) = ((rx.saturating_neg(), 0), (0, ry.saturating_neg()));
    let rising = between([left, (left.0, near.saturating_neg()), (far.saturating_neg(), top.1), top]);
    let falling = between([top, (far, top.1), (rx, near.saturating_neg()), opposite(left)]);
    std::iter::once(top).chain(rising).chain([left]).chain(falling.map(opposite)).collect()
}

/// 半画素 (8/16) の格子へ、0 から遠い側へ丸める。
pub(super) fn half_pixel(value: i128) -> i128 {
    mul(value.signum(), mul(8, floor_div(add(value.saturating_abs(), 4), 8)))
}

/// 円のペンの側線のずれを半画素の格子へ丸める。真ん中は x では中心へ、y では中心から遠い側へ。
fn half_grid((x, y): Pt) -> Pt {
    (mul(x.signum(), half_pixel(sub(x.saturating_abs(), 1))), half_pixel(y))
}

/// 有理数 `num / den` を半画素の格子へ、真ん中を上へ丸める。
fn round_half_grid(num: i128, den: i128) -> i128 {
    mul(8, floor_div(add(num, mul(4, den)), mul(8, den)))
}

/// 有理数 `num / den` を最も近い整数へ丸める。真ん中は上へ。
pub(super) fn round_ratio(num: i128, den: i128) -> i128 {
    floor_div(add(mul(2, num), den), mul(2, den))
}

/// 円のペンの側線が縁を離れる点: 辺 `tail` から `head` の中ほどから、辺の長さの `num / den` だけ進んだ所。
///
/// 中ほどは切り捨てる。y だけは、足りない分 `lift` (0 か 1) を足してから切り捨てる。
fn edge_side(tail: Pt, head: Pt, (num, den): (i128, i128), lift: i128) -> Pt {
    let coordinate = |tail: i128, head: i128, lift: i128| {
        let middle = floor_div(add(add(tail, head), lift), 2);
        let edge = sub(head, tail);
        add(middle, mul(edge.signum(), round_ratio(mul(edge.saturating_abs(), num), den)))
    };
    (coordinate(tail.0, head.0, lift), coordinate(tail.1, head.1, lift))
}

/// 四角いキャップの、進む向き `way` への延長: 太さの半分 `radius` (28.4) を向きへ射影し、最も近い整数へ丸めたもの。
///
/// 射影に使う `way` の長さは、縦横それぞれを画素へ切り捨てた差の長さで、それが 0 なら延ばさない (guest/widenpath.golden の special)。
pub(super) fn extension(radius: i128, way: Pt) -> Pt {
    let whole = (mul(16, floor_div(way.0, 16)), mul(16, floor_div(way.1, 16)));
    let length2 = dot(whole, whole);
    if length2 == 0 {
        return (0, 0);
    }
    // 切り捨てた差は元の半分より短くならないので、延長は太さを越えない。
    let limit = mul(2, radius);
    (nearest_over_root(mul(way.0, radius), length2, limit), nearest_over_root(mul(way.1, radius), length2, limit))
}

/// `value / √length2` に最も近い整数 (真ん中は 0 から遠い側へ)。答えの大きさは `limit` を越えない。
fn nearest_over_root(value: i128, length2: i128, limit: i128) -> i128 {
    let size = value.saturating_abs();
    let (mut low, mut high) = (0, limit);
    while low < high {
        let middle = floor_div(add(add(low, high), 1), 2);
        // middle - 1/2 <= size / √length2
        if over_root(mul(2, size), length2, sub(mul(2, middle), 1)) == Ordering::Less {
            high = sub(middle, 1);
        } else {
            low = middle;
        }
    }
    mul(value.signum(), low)
}

/// `value / √length2` と整数 `than` の大小。
fn over_root(value: i128, length2: i128, than: i128) -> Ordering {
    let square = |v: i128| mul(v.signum(), mul(v, v));
    square(value).cmp(&mul(square(than), length2))
}
