//! 弧を置く箱と、点の向きから角度。

use super::*;

/// win32kfull の vArctan。tan の表を線形に補間し、八分位の規則で 0..360 度へ写す。
pub(super) fn v_arctan(x: f32, y: f32) -> (f32, Quadrant) {
    let mut ax = x;
    let mut ay = y;
    let base;
    let mut octant;
    if negative(ax) {
        ax = -ax;
        base = 3;
        octant = 1;
    } else {
        base = 2;
        octant = 0;
    }
    if negative(ay) {
        ay = -ay;
        octant = base;
    }
    if ay > ax {
        (ax, ay) = (ay, ax);
        octant |= 4;
    }
    let quadrant = Quadrant::of_octant(octant);
    if ax == 0.0 {
        return (0.0, quadrant);
    }
    let ratio = (ay * 32.0) / ax;
    let index = trunc_i32(ratio).clamp(0, 32);
    let frac = fraction(ratio);
    let at = sake_num::host_len(index.unsigned_abs());
    let lo = f32::from_bits(GAEF_ARCTAN.get(at).copied().absent(Absent::PastEnd, 0));
    let hi = f32::from_bits(GAEF_ARCTAN.get(at.saturating_add(1)).copied().absent(Absent::PastEnd, 0));
    let angle = lo + (hi - lo) * frac;
    let adjusted = match octant {
        0 => angle,
        1 => 180.0 - angle,
        2 => 360.0 - angle,
        3 => 180.0 + angle,
        4 => 90.0 - angle,
        5 => 90.0 + angle,
        6 => 270.0 + angle,
        _ => 270.0 - angle,
    };
    (adjusted, quadrant)
}

/// win32kfull の efHalfDiff。整数の `(a-b)/2` を、桁あふれを避ける規則で単精度にする。
pub(super) fn ef_half_diff(a: i32, b: i32) -> f32 {
    let half = a.wrapping_shr(1).wrapping_sub(b.wrapping_shr(1));
    let value = f32_from_i32_exact(half);
    if (a ^ b) & 1 == 0 {
        value
    } else if a & 1 != 0 {
        value + 0.5
    } else {
        value - 0.5
    }
}

/// 径の端点から win32k の角度と象限を求める。矩形は API の右と下をそのまま使う (走査の箱の -1 とは違う)。
pub(super) fn radial_angle([il, it, ir, ib]: [i32; 4], point: Point<i32>) -> (f32, Quadrant) {
    let cy = ef_half_diff(it, ib.wrapping_neg());
    let cx = ef_half_diff(il, ir.wrapping_neg());
    let rx = ef_half_diff(ir, il);
    let ry = ef_half_diff(it, ib);
    if rx == 0.0 || ry == 0.0 {
        // 潰れた箱の弧は、東から一周する (guest/pathmap.golden)。
        return (0.0, Quadrant::First);
    }
    let xn = (f32_from_i32_exact(point.x) - cx) / rx;
    let yn = (f32_from_i32_exact(point.y) - cy) / ry;
    v_arctan(xn, yn)
}

/// 28.4 固定小数点への丸め。win32k の ptlXform と同じく、絶対値で 0.5 を足して床にし、符号を戻す。
pub(in crate::gdi) fn round_fixed(value: f32) -> i64 {
    let magnitude = value.abs();
    let whole = trunc_i32(magnitude);
    let frac = magnitude - f32_from_i32_exact(whole);
    let rounded = if frac >= 0.5 { whole.saturating_add(1) } else { whole };
    let rounded = i64::from(rounded);
    if value < 0.0 { rounded.saturating_neg() } else { rounded }
}

/// 楕円と丸い角の矩形の形を作る箱の、矩形からの取り方 (guest/roundrgn.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 枠を引く図形: 左上の画素から右下の画素まで。
    Framed,
    /// 領域と、枠を引かない図形: 左上は一画素の 4 分の 1 外側、右下は [`Reach::Framed`] より一画素の 4 分の 3 内側。
    Filled,
}

impl Reach {
    /// 一つの軸の画素 `axis` の、28.4 固定小数点の両端 (32 ビットで折り返す)。
    ///
    /// # 契約
    /// - 後: `Framed` は `16 lo` と `16 hi - 16`、`Filled` は `16 lo - 4` と `16 hi - 28` @kani(gdi_extent_ends) @test(sake::guests roundrgn::the_default_host_matches_windows)
    #[must_use]
    pub const fn ends(self, axis: Range<i32>) -> Range<i32> {
        let (lo, hi) = (axis.start.wrapping_mul(16), axis.end.wrapping_mul(16));
        match self {
            Reach::Framed => lo..hi.wrapping_sub(16),
            Reach::Filled => lo.wrapping_sub(4)..hi.wrapping_sub(28),
        }
    }
}

/// 楕円の箱。点は 28.4 固定小数点で、W は右半分、H は上半分のベクトル。写像が回るか傾けば、箱は平行四辺形になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gdi) struct ArcBox {
    /// 右上の角。
    pub(in crate::gdi) a: (i64, i64),
    /// 左上の角。
    pub(in crate::gdi) b: (i64, i64),
    /// 左下の角。
    pub(in crate::gdi) c: (i64, i64),
    /// 右下の角。
    pub(in crate::gdi) d: (i64, i64),
    pub(super) w: (i64, i64),
    pub(super) h: (i64, i64),
    /// 楕円の中心。
    pub(in crate::gdi) center: (i64, i64),
}

impl ArcBox {
    /// API の矩形から win32k の EBOX を作る。右と下の画素は箱に入らない。時計回りなら上下を入れ替えた箱。
    pub(in crate::gdi) fn new(extent: Reach, [l, t, r, b]: [i64; 4], turn: Turn) -> Self {
        let Range { start: ll, end: rr } = extent.ends(wrap_i32(l)..wrap_i32(r));
        let Range { start: tt, end: bb } = extent.ends(wrap_i32(t)..wrap_i32(b));
        let (tt, bb) = match turn {
            Turn::Counterclockwise => (tt, bb),
            Turn::Clockwise => (bb, tt),
        };
        Self::around([ll, tt, rr, bb].map(i64::from))
    }

    /// 28.4 の両端の箱。上端が下端より下なら時計回り。
    pub(in crate::gdi) fn around([ll, tt, rr, bb]: [i64; 4]) -> Self {
        Self::spanned((rr, tt), (ll, tt), (ll, bb))
    }

    /// 28.4 の右上 `a`・左上 `b`・左下 `c` の角の箱。計算は GDI と同じく 32 ビットで折り返す (guest/anglearc.golden の wide と below)。
    pub(in crate::gdi) fn spanned(a: (i64, i64), b: (i64, i64), c: (i64, i64)) -> Self {
        let raw_w = fixed_sub(a, b);
        let raw_h = fixed_sub(b, c);
        let w = (floor_div(raw_w.0.saturating_add(1), 2), floor_div(raw_w.1.saturating_add(1), 2));
        let h = (floor_div(raw_h.0.saturating_add(1), 2), floor_div(raw_h.1.saturating_add(1), 2));
        let center = fixed_add(fixed_add(c, w), h);
        Self { a, b, c, d: fixed_add(c, raw_w), w, h, center }
    }

    /// 角がどれも画素の上にあれば、向かい合う `a` と `c` を 4 分の 1 画素だけ外へ動かした箱。`b` は `c` の左右と `a` の上下に合わせるので、
    /// 回った箱は傾く (guest/pathbare.golden)。
    pub(in crate::gdi) fn grown(self) -> Self {
        let whole = |(x, y): (i64, i64)| x.rem_euclid(16) == 0 && y.rem_euclid(16) == 0;
        if !(whole(self.a) && whole(self.b) && whole(self.c)) {
            return self;
        }
        let across = if self.a.0 > self.c.0 { 4 } else { -4 };
        let down = if self.a.1 >= self.c.1 { 4 } else { -4 };
        let outward = (across, down);
        Self::spanned(fixed_add(self.a, outward), (fixed_sub(self.b, outward).0, fixed_add(self.b, outward).1), fixed_sub(self.c, outward))
    }

    /// 単位円の座標を箱の 28.4 固定小数点へ写す。乗算と加算は単精度で行い、それから整数へ丸める。
    pub(super) fn xform(&self, point: (f32, f32)) -> (i64, i64) {
        let small = |v: i64| f32_from_i32_exact(i32::clamped(v));
        let (xn, yn) = point;
        let x = small(self.w.0) * xn + small(self.h.0) * yn;
        let y = small(self.w.1) * xn + small(self.h.1) * yn;
        fixed_add((round_fixed(x), round_fixed(y)), self.center)
    }
}
