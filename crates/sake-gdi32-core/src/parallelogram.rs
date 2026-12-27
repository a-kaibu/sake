//! PlgBlt の、平行四辺形の画素と転送元の矩形の画素の対応。

use sake_geom::{Point, Size};
use sake_raster::division::floor_div;
use sake_raster::gdi::region::Area;

/// 転送元の (0,0) が上左、(幅,0) の向きが上右、(0,高さ) の向きが下左の点へ写る平行四辺形。
///
/// 実機で測った規則 (guest/gdiplg.golden): 転送先の画素ごとに逆のアフィン写像で転送元の位置を求め、切り捨てた画素を写す。
/// 逆の位置が転送元の矩形の内側の画素だけが写る。
///
/// 写像は整数の有理数演算で解く: dst = p0 + (u/sw)(p1-p0) + (v/sh)(p2-p0) を u,v について解くと
/// u = sw·sh·(dx·D - B·dy)/det (切り捨ては床)。ちょうど半分の位置は下へ切り捨てる (guest/gdiplg.golden の shear)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parallelogram {
    corners: [Point<i64>; 3],
    source: Size<i64>,
    a: i64,
    b: i64,
    c: i64,
    d: i64,
    det: i64,
    scale: i64,
}

/// 3 点の作る形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 面積が無い。何も写らない。
    Flat,
    /// 面積がある。
    Spread(Parallelogram),
}

/// 転送先の画素に写るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// 平行四辺形の外。転送先は変わらない。
    Outside,
    /// 転送元の矩形を上の行から並べた中の番号。
    Source(usize),
}

impl Parallelogram {
    /// 装置の座標の上左・上右・下左の点と、転送元の大きさから作る。係数が 64 ビットに収まらなければ `None`。
    #[must_use]
    pub fn shape(corners: [Point<i64>; 3], source: Size<i64>) -> Option<Shape> {
        let [p0, p1, p2] = corners;
        let (sw, sh) = (source.width, source.height);
        let a = p1.x.checked_sub(p0.x)?.checked_mul(sh)?;
        let b = p2.x.checked_sub(p0.x)?.checked_mul(sw)?;
        let c = p1.y.checked_sub(p0.y)?.checked_mul(sh)?;
        let d = p2.y.checked_sub(p0.y)?.checked_mul(sw)?;
        let det = a.checked_mul(d)?.checked_sub(b.checked_mul(c)?)?;
        if det == 0 {
            return Some(Shape::Flat);
        }
        Some(Shape::Spread(Parallelogram { corners, source, a, b, c, d, det, scale: sw.checked_mul(sh)? }))
    }

    /// 4 つの角を全て含む矩形 (走査する範囲)。角が 64 ビットに収まらなければ `None`。
    #[must_use]
    pub fn bounds(&self) -> Option<Area> {
        let [p0, p1, p2] = self.corners;
        let x3 = p2.x.checked_add(p1.x.checked_sub(p0.x)?)?;
        let y3 = p2.y.checked_add(p1.y.checked_sub(p0.y)?)?;
        Some(Area {
            left: p0.x.min(p1.x).min(p2.x).min(x3),
            top: p0.y.min(p1.y).min(p2.y).min(y3),
            right: p0.x.max(p1.x).max(p2.x).max(x3).checked_add(1)?,
            bottom: p0.y.max(p1.y).max(p2.y).max(y3).checked_add(1)?,
        })
    }

    /// 転送先の画素 `at` に写るもの。途中の積が 64 ビットに収まらなければ `None`。
    #[must_use]
    pub fn pick(&self, at: Point<i64>) -> Option<Pick> {
        let [p0, ..] = self.corners;
        let dx = at.x.checked_sub(p0.x)?;
        let dy = at.y.checked_sub(p0.y)?;
        let unum = dx.checked_mul(self.d)?.checked_sub(self.b.checked_mul(dy)?)?.checked_mul(self.scale)?;
        let vnum = self.a.checked_mul(dy)?.checked_sub(dx.checked_mul(self.c)?)?.checked_mul(self.scale)?;
        let su = floor_div(unum, self.det);
        let sv = floor_div(vnum, self.det);
        if su < 0 || su >= self.source.width || sv < 0 || sv >= self.source.height {
            return Some(Pick::Outside);
        }
        let index = usize::try_from(sv).ok()?.checked_mul(usize::try_from(self.source.width).ok()?)?.checked_add(usize::try_from(su).ok()?)?;
        Some(Pick::Source(index))
    }
}

#[cfg(test)]
mod tests;
