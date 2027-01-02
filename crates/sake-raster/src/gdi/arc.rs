//! 楕円の弧の幾何。win32k の角度表・3 次ベジェ・28.4 固定小数点の規則。
//!
//! ここでは画素を書かず、弧の制御点と平坦化した点を返す。描画は `draw` が行う。
mod bezier;

use self::bezier::{append_partial, fixed_add, fixed_sub, full_quadrant_points, append_full_quadrant};

mod frame;

pub use self::frame::{Reach};
pub(super) use self::frame::{round_fixed, ArcBox};
use self::frame::{v_arctan, ef_half_diff, radial_angle};

mod trig;

use self::trig::{GAEF_ARCTAN, FP_4DIV3, FP_3_0, FP_EPSILON, Quadrant, negative, fraction, ef_sin, ef_cos, cos_sin, cos_sin_precise};

use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::division::floor_div;
use crate::geom::{Point, Rect, Size};
use crate::single::trunc_i32;
use std::ops::Range;

/// 図形の輪郭の向き (SetArcDirection)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// 反時計回り。
    Counterclockwise,
    /// 時計回り。
    Clockwise,
}

/// 全象限の制御点を整数計算で寄せる係数 (1 - κ) の上位 32 ビット。
const ARC_INSET_MAGIC: i64 = 0x729d_7775;

/// i32 を IEEE 単精度へ写す。cvtdq2ps と同じく最も近い値へ偶数丸めする (Rust の `as` は使えない)。
pub(super) const fn f32_from_i32_exact(value: i32) -> f32 {
    if value == 0 {
        return 0.0;
    }
    let sign = if value < 0 { 0x8000_0000u32 } else { 0 };
    let magnitude = value.unsigned_abs();
    let mut precision = 31u32.saturating_sub(magnitude.leading_zeros());
    let shift = precision.saturating_sub(23);
    let mut base = magnitude.unbounded_shr(shift);
    if shift != 0 {
        let mask = 1u32.unbounded_shl(shift).saturating_sub(1);
        let half = 1u32.unbounded_shl(shift.saturating_sub(1));
        let rest = magnitude & mask;
        if rest > half || (rest == half && base & 1 != 0) {
            base = base.saturating_add(1);
        }
    } else {
        base = magnitude.unbounded_shl(23u32.saturating_sub(precision));
    }
    if base == 0x0100_0000 {
        base = base.unbounded_shr(1);
        precision = precision.saturating_add(1);
    }
    let exponent = 127u32.saturating_add(precision);
    let bits = sign | exponent << 23 | (base & 0x007f_ffff);
    f32::from_bits(bits)
}

/// i64 の下位 32 ビットを符号つきで読む。
#[must_use]
pub const fn wrap_i32(value: i64) -> i32 {
    let [b0, b1, b2, b3, ..] = value.to_le_bytes();
    i32::from_le_bytes([b0, b1, b2, b3])
}

/// 32 ビットで折り返した値。
pub(super) const fn wrap(value: i64) -> i64 {
    let wrapped = wrap_i32(value);
    // i64::from は const でない。負なら上の 32 ビットを 1 で埋める。
    let high = if wrapped < 0 { 0xFF } else { 0 };
    let [b0, b1, b2, b3] = wrapped.to_le_bytes();
    i64::from_le_bytes([b0, b1, b2, b3, high, high, high, high])
}

/// 楕円のベジェの制御点が辺から入る距離 `value × (7 − 4√2) / divisor` の床。
fn ellipse_inset_floor(value: i64, divisor: i64) -> i64 {
    if value <= 0 || divisor <= 0 {
        return 0;
    }
    let v = i128::from(value);
    let square = v.saturating_mul(v).saturating_mul(32).isqrt();
    let n = v.saturating_mul(7).saturating_sub(square);
    i64::clamped(floor_div(n.saturating_sub(1), i128::from(divisor)))
}

/// 符号つきの幅の制御点の距離。`up` なら正の側で天井にする。
fn ellipse_signed_inset(value: i64, up: bool) -> i64 {
    let floor = if value >= 0 { ellipse_inset_floor(value, 6) } else { ellipse_inset_floor(value.saturating_neg(), 6).saturating_add(1).saturating_neg() };
    floor.saturating_add(i64::from(up && value != 0))
}

/// Ellipse の枠の 1 軸の 28.4 の両端。GDI と同じく 32 ビットで折り返す。
const fn ellipse_axis_fixed(lo: i64, hi: i64) -> Option<(i32, i32)> {
    let (lo, hi) = (wrap_i32(lo), wrap_i32(hi));
    let (a, b) = (lo.wrapping_mul(16), hi.wrapping_mul(16));
    let width = b.wrapping_sub(a);
    if width == 0 || width == i32::MIN {
        return None;
    }
    if width > 0 {
        let ends = Reach::Framed.ends(lo..hi);
        return Some((ends.start, ends.end));
    }
    Some((a.wrapping_sub(16), b))
}

/// 画素の矩形の Ellipse の枠の 4 つの 3 次ベジェをつないだ 13 の点 (28.4)。右端の中ほどから `turn` の向き。大きさが無ければ `None`。
#[must_use]
pub(super) fn ellipse_frame(Rect { left, top, right, bottom }: Rect<i64>, turn: Turn) -> Option<[(i64, i64); 13]> {
    let (fl, fr) = ellipse_axis_fixed(left, right)?;
    let (ft, fb) = ellipse_axis_fixed(top, bottom)?;
    Some(ellipse_ends([fl, ft, fr, fb], turn))
}

/// 28.4 の `[左, 上, 右, 下]` の両端に入る楕円の 4 つの 3 次ベジェをつないだ 13 の点。右端の中ほどから `turn` の向き。
pub(super) fn ellipse_ends([fl, ft, fr, fb]: [i32; 4], turn: Turn) -> [(i64, i64); 13] {
    let vx = fr.wrapping_sub(fl);
    let vy = fb.wrapping_sub(ft);
    let cx = fl.wrapping_add(vx / 2);
    let cy = ft.wrapping_add(vy / 2);
    let dx = i32::clamped(ellipse_signed_inset(i64::from(vx), false));
    let dy = i32::clamped(ellipse_signed_inset(i64::from(vy), turn == Turn::Counterclockwise));
    let xp = fr.wrapping_sub(dx);
    let xm = fl.wrapping_add(dx);
    let ym = ft.wrapping_add(dy);
    let yp = fb.wrapping_sub(dy);
    let points = [(fr, cy), (fr, ym), (xp, ft), (cx, ft), (xm, ft), (fl, ym), (fl, cy), (fl, yp), (xm, fb), (cx, fb), (xp, fb), (fr, yp), (fr, cy)];
    points.map(|(x, y)| {
        let y = match turn {
            Turn::Counterclockwise => y,
            Turn::Clockwise => ft.wrapping_add(fb).wrapping_sub(y),
        };
        (i64::from(x), i64::from(y))
    })
}

/// 箱に入る楕円の 4 つの 3 次ベジェをつないだ 13 の点 (28.4)。右端の中ほどから箱の向き。
pub(super) fn whole_ellipse(arcbox: &ArcBox) -> Vec<(i64, i64)> {
    let mut controls = Vec::from([fixed_add(arcbox.d, arcbox.h)]);
    for quadrant in [Quadrant::First, Quadrant::Second, Quadrant::Third, Quadrant::Fourth] {
        append_full_quadrant(&mut controls, arcbox, quadrant);
    }
    controls
}

/// RoundRect の 4 つの角の 3 次ベジェ (28.4)。右の辺の端から箱の向きに並び、角の間は直線で結ぶ。角は win32k の直径から半径への単精度の換算と最も近い固定小数点への丸めを使う。
///
/// `corner` は角の楕円の幅と高さで、論理の矩形 `[l, t, r, b]` の幅と高さに対する比だけが効く。
pub(super) fn round_corners(arcbox: &ArcBox, [il, it, ir, ib]: [i32; 4], corner: Size<i32>) -> [[(i64, i64); 4]; 4] {
    let half_w = ef_half_diff(ir, il).abs();
    let half_h = ef_half_diff(ib, it).abs();
    let flat = half_w == 0.0 || half_h == 0.0;
    let scale = |value: i32, half: f32| {
        if flat {
            0.0
        } else {
            let magnitude = value.saturating_neg().unsigned_abs();
            let ratio = f32_from_i32_exact(i32::clamped(magnitude)) / half;
            if ratio > 2.0 { 1.0 } else { ratio * 0.5 }
        }
    };
    let sx = scale(corner.width, half_w);
    let sy = scale(corner.height, half_h);
    let small = |v: i64| f32_from_i32_exact(i32::clamped(v));
    let rounded = |v: f32| round_fixed(v);
    let w = (rounded(small(arcbox.w.0) * sx), rounded(small(arcbox.w.1) * sx));
    let h = (rounded(small(arcbox.h.0) * sy), rounded(small(arcbox.h.1) * sy));
    let corner = |start: (i64, i64), quadrant: Quadrant| {
        let [c1, c2, end] = full_quadrant_points(arcbox, w, h, quadrant);
        [start, c1, c2, end]
    };
    [
        corner(fixed_sub(arcbox.a, h), Quadrant::First),
        corner(fixed_add(arcbox.b, w), Quadrant::Second),
        corner(fixed_add(arcbox.c, h), Quadrant::Third),
        corner(fixed_sub(arcbox.d, w), Quadrant::Fourth),
    ]
}

/// 弧の端: 単位円の点と角度と象限。
type ArcEnd = ((f32, f32), f32, Quadrant);

/// 弧の端 `from` から `to` までの制御点を足す (win32k の bPartialArc)。`beyond` でなければ一つのベジェ、
/// `beyond` なら次の軸までと、間の全ての象限と、終わりの象限の軸から。
#[flux_rs::spec(fn(&mut Vec<(i64, i64)>, &ArcBox, ArcEnd, ArcEnd, bool))]
fn append_arc(controls: &mut Vec<(i64, i64)>, arcbox: &ArcBox, (v0, a0, q0): ArcEnd, (v1, a1, q1): ArcEnd, beyond: bool) {
    if !beyond {
        append_partial(controls, arcbox, v0, a0, v1, a1);
        return;
    }
    let qnext = q0.next();
    // 270 度から東へ跨ぐ partial 象限は 360 度で終わる。
    let boundary_angle = if qnext == Quadrant::First && a0 != 0.0 { 360.0 } else { qnext.start_angle() };
    append_partial(controls, arcbox, v0, a0, qnext.axis(), boundary_angle);
    let mut quadrant = qnext;
    while quadrant != q1 {
        append_full_quadrant(controls, arcbox, quadrant);
        quadrant = quadrant.next();
    }
    append_partial(controls, arcbox, q1.axis(), q1.start_angle(), v1, a1);
}

/// AngleArc の単位円の点の象限。軸の上の点は、東と北は次の象限の始まり、西は第三、南は第四に入る。
fn quadrant_of((x, y): (f32, f32)) -> Quadrant {
    if y < 0.0 {
        if x >= 0.0 { Quadrant::Fourth } else { Quadrant::Third }
    } else if x > 0.0 {
        Quadrant::First
    } else if y == 0.0 {
        Quadrant::Third
    } else {
        Quadrant::Second
    }
}

/// 箱に入る楕円の、`start` 度から `sweep` 度の弧の制御点 (win32kfull の AngleArc、kikizake の GDI.PATH.ANGLEARC)。
/// 角度は箱の向きに増え、`sweep` は 0 以上。一周を越えた分は 8 周まで重ねて回る。時計回りの余弦は、符号を戻した角度の表の値
/// (guest/pathbare.golden の mode.pen.4.12.1)。
///
/// # 契約
/// - 後: 3n+1 個の点で、最初の点が弧の始まり @test(super::figure::tests::angle_arcs_match_the_measured_paths)
pub(super) fn angle_arc(arcbox: &ArcBox, turn: Turn, start: f32, sweep: f32) -> Vec<(i64, i64)> {
    /// 弧の角度の表の範囲。越えた角度は、単位円の点から取り直す。
    const TABLE: std::ops::RangeInclusive<f32> = -3600.0..=3600.0;
    let mut a0 = start;
    let quarters = trunc_i32(sweep * (1.0 / 90.0));
    let turns = floor_div(quarters, 4).min(8);
    let mut quarters = quarters;
    let mut a1 = a0 + sweep;
    let reach = a1 - a0;
    let precise = reach != 0.0 && reach < FP_3_0;
    let point = |degrees: f32| match turn {
        _ if precise => cos_sin_precise(degrees),
        Turn::Counterclockwise => cos_sin(degrees),
        Turn::Clockwise => (ef_cos(-degrees), ef_sin(degrees)),
    };
    let (v0, v1) = (point(a0), point(a1));
    let (mut q0, mut q1) = (quadrant_of(v0), quadrant_of(v1));
    if !TABLE.contains(&a0) {
        (a0, q0) = v_arctan(v0.0, v0.1);
    }
    if !TABLE.contains(&a1) {
        (a1, q1) = v_arctan(v1.0, v1.1);
        quarters = q0.until(q1);
        if quarters == 0 && a0 > a1 {
            quarters = 3;
        }
    }
    let over = quarters & 3;
    let (from, to) = ((v0, a0, q0), (v1, a1, q1));
    let mut controls = Vec::new();
    append_arc(&mut controls, arcbox, from, to, over != 0);
    for _ in 0..turns {
        append_arc(&mut controls, arcbox, to, from, over != 3);
        append_arc(&mut controls, arcbox, from, to, over != 0);
    }
    controls
}

/// 箱に入る楕円の、径の点 `start` から `end` までの箱の向きの弧 (win32k の bPartialArc)。3n+1 個の 3 次ベジェの制御点。
///
/// 角度は論理の矩形 `rect` の中で測る。上下の順は箱と同じ (時計回りなら上端が下)。
pub(super) fn arc_controls(arcbox: &ArcBox, rect: [i32; 4], start: Point<i32>, end: Point<i32>) -> Vec<(i64, i64)> {
    let (a0, q0) = radial_angle(rect, start);
    let (a1, q1) = radial_angle(rect, end);
    let precise = a0 != a1 && (a1 - a0).abs() < FP_3_0;
    let (v0, v1) = if precise {
        (cos_sin_precise(a0), cos_sin_precise(a1))
    } else {
        (cos_sin(a0), cos_sin(a1))
    };
    let mut controls = Vec::new();
    append_arc(&mut controls, arcbox, (v0, a0, q0), (v1, a1, q1), q0 != q1 || a1 <= a0);
    controls
}

#[cfg(kani)]
mod proofs;
