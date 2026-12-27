//! 弧のベジエの制御点。

use super::*;

/// 整数の半分のベクトルへ掛ける 1-κ の近似。win32k は 64 ビットの積の上位 32 ビットを算術シフトで取る。
pub(super) fn inset_magic(value: i64) -> i64 {
    i64::clamped(i128::from(value).saturating_mul(i128::from(ARC_INSET_MAGIC)) >> 32)
}

/// partial 象限の 3 次ベジェ 4 点を単位円上に作る。
pub(super) fn partial_controls(p0: (f32, f32), a0: f32, p3: (f32, f32), a3: f32) -> [(f32, f32); 4] {
    let (x0, y0) = p0;
    let (x3, y3) = p3;
    let cross = x0 * y3 - y0 * x3;
    if cross.abs() <= FP_EPSILON {
        return [p0, p0, p3, p3];
    }
    let half = (a3 - a0) * 0.5;
    let cosine = ef_cos(half).abs();
    let k = FP_4DIV3 * cosine / (cosine + 1.0);
    let ux = (y3 - y0) / cross;
    let uy = (x0 - x3) / cross;
    let m = 1.0 - k;
    let c1 = (m * x0 + k * ux, m * y0 + k * uy);
    let c2 = (m * x3 + k * ux, m * y3 + k * uy);
    [p0, c1, c2, p3]
}

/// partial 象限の点を固定小数点へ写して制御点の列へ足す。列が既にあれば先頭は重ねない。
#[flux_rs::spec(fn(&mut Vec<(i64, i64)>, &ArcBox, (f32, f32), f32, (f32, f32), f32))]
pub(super) fn append_partial(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, p0: (f32, f32), a0: f32, p3: (f32, f32), a3: f32) {
    let [start, first, second, end] = partial_controls(p0, a0, p3, a3);
    if chain.is_empty() {
        chain.push(arcbox.xform(start));
    }
    chain.push(arcbox.xform(first));
    chain.push(arcbox.xform(second));
    chain.push(arcbox.xform(end));
}

/// 28.4 の点へベクトルを足す。32 ビットで折り返す。
pub(super) const fn fixed_add(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (wrap(p.0.wrapping_add(u.0)), wrap(p.1.wrapping_add(u.1)))
}

/// 28.4 の点からベクトルを引く。32 ビットで折り返す。
pub(super) const fn fixed_sub(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (wrap(p.0.wrapping_sub(u.0)), wrap(p.1.wrapping_sub(u.1)))
}

/// 全象限の 3 つの点 (2 つの制御点と終点) を整数規則で求める。
pub(super) fn full_quadrant_points(arcbox: &ArcBox, w: (i64, i64), h: (i64, i64), quadrant: Quadrant) -> [(i64, i64); 3] {
    let mw = (inset_magic(w.0), inset_magic(w.1));
    let mh = (inset_magic(h.0), inset_magic(h.1));
    match quadrant {
        Quadrant::First => [fixed_sub(arcbox.a, mh), fixed_sub(arcbox.a, mw), fixed_sub(arcbox.a, w)],
        Quadrant::Second => [fixed_add(arcbox.b, mw), fixed_sub(arcbox.b, mh), fixed_sub(arcbox.b, h)],
        Quadrant::Third => [fixed_add(arcbox.c, mh), fixed_add(arcbox.c, mw), fixed_add(arcbox.c, w)],
        Quadrant::Fourth => [fixed_sub(arcbox.d, mw), fixed_add(arcbox.d, mh), fixed_add(arcbox.d, h)],
    }
}

/// 全象限の 3 つの点 (2 つの制御点と終点) を整数規則で足す。
#[flux_rs::spec(fn(&mut Vec<(i64, i64)>, &ArcBox, Quadrant))]
pub(super) fn append_full_quadrant(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, quadrant: Quadrant) {
    chain.extend(full_quadrant_points(arcbox, arcbox.w, arcbox.h, quadrant));
}
