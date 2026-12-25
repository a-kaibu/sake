//! 楕円の弧の幾何。win32k の角度表・3 次ベジェ・28.4 固定小数点の規則。
//!
//! ここでは画素を書かず、弧の制御点と平坦化した点を返す。描画は `draw` が行う。
use sake_num::Clamped;
use crate::division::floor_div;
use crate::single::trunc_i32;

use super::bezier;

/// 図形の輪郭の向き (SetArcDirection)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// 反時計回り。
    Counterclockwise,
    /// 時計回り。
    Clockwise,
}

/// win32kbase の gaefSin。1 象限を 32 等分した正弦の表。
const GAEF_SIN: [u32; 33] = [
    0x0000_0000, 0x3d48_fb30, 0x3dc8_bd36, 0x3e16_4083, 0x3e47_c5c2, 0x3e78_cfcc, 0x3e94_a031, 0x3eac_7cd4,
    0x3ec3_ef15, 0x3eda_e880, 0x3ef1_5aea, 0x3f03_9c3d, 0x3f0e_39da, 0x3f18_7fc0, 0x3f22_6799, 0x3f2b_eb4a,
    0x3f35_04f3, 0x3f3d_aef9, 0x3f45_e403, 0x3f4d_9f02, 0x3f54_db31, 0x3f5b_941a, 0x3f61_c598, 0x3f67_6bd8,
    0x3f6c_835e, 0x3f71_0908, 0x3f74_fa0b, 0x3f78_53f8, 0x3f7b_14be, 0x3f7d_3aac, 0x3f7e_c46d, 0x3f7f_b10f,
    0x3f80_0000,
];

/// win32kbase の gaefArctan。atan(i/32) を度数で持つ表。33 番目は後ろの 0。
const GAEF_ARCTAN: [u32; 34] = [
    0x0000_0000, 0x3fe5_1bca, 0x4064_e2aa, 0x40ab_62eb, 0x40e4_0022, 0x410e_172e, 0x4129_ea1c, 0x4145_6ce7,
    0x4160_9474, 0x417b_5695, 0x418a_d50b, 0x4197_c365, 0x41a4_72c8, 0x41b0_e026, 0x41bd_08f7, 0x41c8_eb2f,
    0x41d4_853a, 0x41df_d5f7, 0x41ea_dcae, 0x41f5_9908, 0x4200_0583, 0x4205_197c, 0x420a_08ba, 0x420e_d3a7,
    0x4213_7ac6, 0x4217_feb4, 0x421c_601d, 0x4220_9fbe, 0x4224_be63, 0x4228_bcdf, 0x422c_9c0c, 0x4230_5ccb,
    0x4234_0000, 0x0000_0000,
];

/// 32/90 (32 等分の表へ角度を写す因子)。
const FP_SINE_FACTOR: f32 = f32::from_bits(0x3eb6_0b61);
/// 4/3。
const FP_4DIV3: f32 = f32::from_bits(0x3faa_aaab);
/// win32kbase の FP_PI (標準の pi より 1 ulp 低い)。
const FP_PI: f32 = f32::from_bits(0x4049_0fda);
/// 小さい角度差で表の余弦・正弦を捨てる境界。
const FP_3_0: f32 = 3.0;
/// 2^-16。端点がほぼ同じ方向かを決めるしきい値。
const FP_EPSILON: f32 = f32::from_bits(0x3780_0000);
/// 反時計回りの象限 (`First` は 0 度から 90 度)。表を番号で引かず、象限ごとの値を match で決める
/// (番号が 0 から 3 の外になる値を型で持てない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quadrant {
    /// 0 度から 90 度。
    First,
    /// 90 度から 180 度。
    Second,
    /// 180 度から 270 度。
    Third,
    /// 270 度から 360 度。
    Fourth,
}

impl Quadrant {
    /// 反時計回りの次の象限。
    const fn next(self) -> Quadrant {
        match self {
            Quadrant::First => Quadrant::Second,
            Quadrant::Second => Quadrant::Third,
            Quadrant::Third => Quadrant::Fourth,
            Quadrant::Fourth => Quadrant::First,
        }
    }

    /// 反時計回りに `to` まで進む象限の数。
    fn until(self, to: Quadrant) -> i32 {
        let mut quadrant = self;
        let mut count = 0;
        while quadrant != to {
            quadrant = quadrant.next();
            count = i32::saturating_add(count, 1);
        }
        count
    }

    /// 象限の始まりの角度 (度)。
    const fn start_angle(self) -> f32 {
        match self {
            Quadrant::First => 0.0,
            Quadrant::Second => 90.0,
            Quadrant::Third => 180.0,
            Quadrant::Fourth => 270.0,
        }
    }

    /// 象限の始まりの単位ベクトル `(cos,sin)`。
    const fn axis(self) -> (f32, f32) {
        match self {
            Quadrant::First => (1.0, 0.0),
            Quadrant::Second => (0.0, 1.0),
            Quadrant::Third => (-1.0, 0.0),
            Quadrant::Fourth => (0.0, -1.0),
        }
    }

    /// vArctan の八分位 (下位 2 ビットが基の向き、4 が対角を越えた印) の象限。
    const fn of_octant(octant: u32) -> Quadrant {
        match octant & 3 {
            0 => Quadrant::First,
            1 => Quadrant::Second,
            2 => Quadrant::Fourth,
            _ => Quadrant::Third,
        }
    }
}
/// 全象限の制御点を整数計算で寄せる係数 (1 - κ) の上位 32 ビット。
const ARC_INSET_MAGIC: i64 = 0x729d_7775;

/// i32 を IEEE 単精度へ写す。cvtdq2ps と同じく最も近い値へ偶数丸めする (Rust の `as` は使えない)。
fn f32_from_i32_exact(value: i32) -> f32 {
    if value == 0 {
        return 0.0;
    }
    let sign = if value < 0 { 0x8000_0000u32 } else { 0 };
    let magnitude = value.unsigned_abs();
    let mut precision = 31u32.saturating_sub(magnitude.leading_zeros());
    let shift = precision.saturating_sub(23);
    let mut base = magnitude.checked_shr(shift).unwrap_or(0);
    if shift != 0 {
        let mask = 1u32.checked_shl(shift).unwrap_or(0).saturating_sub(1);
        let half = 1u32.checked_shl(shift.saturating_sub(1)).unwrap_or(0);
        let rest = magnitude & mask;
        if rest > half || (rest == half && base & 1 != 0) {
            base = base.saturating_add(1);
        }
    } else {
        base = magnitude.checked_shl(23u32.saturating_sub(precision)).unwrap_or(0);
    }
    if base == 0x0100_0000 {
        base = base.checked_shr(1).unwrap_or(0);
        precision = precision.saturating_add(1);
    }
    let exponent = 127u32.saturating_add(precision);
    let bits = sign | exponent.checked_shl(23).unwrap_or(0) | (base & 0x007f_ffff);
    f32::from_bits(bits)
}

/// `value` の負の符号を見る。IEEE の -0 は win32k の comiss と同じく負に数えない。
fn negative(value: f32) -> bool {
    value.is_sign_negative() && value != 0.0
}

/// `value` から切り捨てた整数を引いた小数部。引き算は単精度。
fn fraction(value: f32) -> f32 {
    value - f32_from_i32_exact(trunc_i32(value))
}

/// win32kbase の efSin。角度を 32 等分の正弦表で線形に補間する。
fn ef_sin(degrees: f32) -> f32 {
    let neg = negative(degrees);
    let magnitude = if neg { -degrees } else { degrees };
    let scaled = magnitude * FP_SINE_FACTOR;
    let index_float = trunc_i32(scaled);
    let frac = fraction(scaled);
    let quadrant = index_float.checked_shr(5).unwrap_or(0);
    let index = sake_num::host_len((index_float & 31).unsigned_abs());
    let mut sign = i32::from(neg);
    let positive_sign = i32::from(!neg);
    if quadrant & 2 != 0 {
        sign = positive_sign;
    }
    let value = if quadrant & 1 != 0 {
        let hi = f32::from_bits(GAEF_SIN.get(32usize.saturating_sub(index)).copied().unwrap_or(0));
        let lo = f32::from_bits(GAEF_SIN.get(31usize.saturating_sub(index)).copied().unwrap_or(0));
        hi - (hi - lo) * frac
    } else {
        let lo = f32::from_bits(GAEF_SIN.get(index).copied().unwrap_or(0));
        let hi = f32::from_bits(GAEF_SIN.get(index.saturating_add(1)).copied().unwrap_or(0));
        lo + (hi - lo) * frac
    };
    if sign != 0 { -value } else { value }
}

/// win32kbase の efCos。efSin(degrees + 90) そのもの。
fn ef_cos(degrees: f32) -> f32 {
    ef_sin(degrees + 90.0)
}

/// win32kfull の vCosSin が並べる `(cos, sin)`。
fn cos_sin(degrees: f32) -> (f32, f32) {
    (ef_cos(degrees), ef_sin(degrees))
}

/// 3 度未満の弧で使う Taylor 級数の余弦・正弦。win32kfull 0x14032d618 の逐次単精度の規則。
fn cos_sin_precise(degrees: f32) -> (f32, f32) {
    let input_negative = negative(degrees);
    let magnitude = if input_negative { -degrees } else { degrees };
    let turns = magnitude / 360.0;
    let mut reduced = fraction(turns) * 360.0;
    let mirror180 = if 180.0 - reduced < 0.0 {
        reduced = 360.0 - reduced;
        true
    } else {
        false
    };
    let mirror90 = if 90.0 - reduced < 0.0 {
        reduced = 180.0 - reduced;
        true
    } else {
        false
    };
    let radians = FP_PI * reduced / 180.0;
    let mut sine = radians;
    let mut cosine = 1.0;
    let mut power = radians;
    let mut factorial = 2.0;
    let mut next = 2.0;
    for term_index in 2..=12u32 {
        power *= radians;
        let mut term = power / factorial;
        if term_index & 2 != 0 {
            term = -term;
        }
        if term_index & 1 != 0 {
            sine += term;
        } else {
            cosine += term;
        }
        next += 1.0;
        factorial *= next;
    }
    if input_negative != mirror180 {
        sine = -sine;
    }
    if mirror90 {
        cosine = -cosine;
    }
    (cosine, sine)
}

/// win32kfull の vArctan。tan の表を線形に補間し、八分位の規則で 0..360 度へ写す。
fn v_arctan(x: f32, y: f32) -> (f32, Quadrant) {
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
    let lo = f32::from_bits(GAEF_ARCTAN.get(at).copied().unwrap_or(0));
    let hi = f32::from_bits(GAEF_ARCTAN.get(at.saturating_add(1)).copied().unwrap_or(0));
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
fn ef_half_diff(a: i32, b: i32) -> f32 {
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

/// i64 の下位 32 ビットを符号つきで読む。
#[must_use]
pub const fn wrap_i32(value: i64) -> i32 {
    let [b0, b1, b2, b3, ..] = value.to_le_bytes();
    i32::from_le_bytes([b0, b1, b2, b3])
}

/// 32 ビットで折り返した値。
const fn wrap(value: i64) -> i64 {
    let wrapped = wrap_i32(value);
    // i64::from は const でない。負なら上の 32 ビットを 1 で埋める。
    let high = if wrapped < 0 { 0xFF } else { 0 };
    let [b0, b1, b2, b3] = wrapped.to_le_bytes();
    i64::from_le_bytes([b0, b1, b2, b3, high, high, high, high])
}

/// 径の端点から win32k の角度と象限を求める。矩形は API の右と下をそのまま使う (走査の箱の -1 とは違う)。
fn radial_angle(l: i64, t: i64, r: i64, b: i64, point: (i64, i64)) -> (f32, Quadrant) {
    let (il, it, ir, ib) = (wrap_i32(l), wrap_i32(t), wrap_i32(r), wrap_i32(b));
    let cy = ef_half_diff(it, ib.wrapping_neg());
    let cx = ef_half_diff(il, ir.wrapping_neg());
    let rx = ef_half_diff(ir, il);
    let ry = ef_half_diff(it, ib);
    let xn = (f32_from_i32_exact(wrap_i32(point.0)) - cx) / rx;
    let yn = (f32_from_i32_exact(wrap_i32(point.1)) - cy) / ry;
    v_arctan(xn, yn)
}

/// 28.4 固定小数点への丸め。win32k の ptlXform と同じく、絶対値で 0.5 を足して床にし、符号を戻す。
fn round_fixed(value: f32) -> i64 {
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
    /// 一つの軸の `[lo, hi)` の画素の、28.4 固定小数点の両端 (32 ビットで折り返す)。
    ///
    /// # 契約
    /// - 後: `Framed` は `16 lo` と `16 hi - 16`、`Filled` は `16 lo - 4` と `16 hi - 28` @kani(gdi_extent_ends) @test(sake::guests roundrgn::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 座標はどの値でも (証明 gdi_extent_ends が全ての値を確かめる)
    #[must_use]
    pub const fn ends(self, lo: i32, hi: i32) -> (i32, i32) {
        let (lo, hi) = (lo.wrapping_mul(16), hi.wrapping_mul(16));
        match self {
            Reach::Framed => (lo, hi.wrapping_sub(16)),
            Reach::Filled => (lo.wrapping_sub(4), hi.wrapping_sub(28)),
        }
    }
}

/// 軸に沿った楕円の箱。点は 28.4 固定小数点で、W は右半分、H は上半分のベクトル。
struct ArcBox {
    a: (i64, i64),
    b: (i64, i64),
    c: (i64, i64),
    d: (i64, i64),
    w: (i64, i64),
    h: (i64, i64),
    center: (i64, i64),
}

impl ArcBox {
    /// API の矩形から win32k の EBOX を作る。右と下の画素は箱に入らない。時計回りなら上下を入れ替えた箱。
    fn new(extent: Reach, [l, t, r, b]: [i64; 4], turn: Turn) -> Self {
        let (ll, rr) = extent.ends(wrap_i32(l), wrap_i32(r));
        let (tt, bb) = extent.ends(wrap_i32(t), wrap_i32(b));
        let (tt, bb) = match turn {
            Turn::Counterclockwise => (tt, bb),
            Turn::Clockwise => (bb, tt),
        };
        Self::around([ll, tt, rr, bb].map(i64::from))
    }

    /// 28.4 の両端の箱。上端が下端より下なら時計回り。計算は GDI と同じく 32 ビットで折り返す (guest/anglearc.golden の wide と below)。
    fn around([ll, tt, rr, bb]: [i64; 4]) -> Self {
        let a = (rr, tt);
        let bp = (ll, tt);
        let c = (ll, bb);
        let d = (rr, bb);
        let raw_w = fixed_sub(a, bp);
        let raw_h = fixed_sub(bp, c);
        let w = (floor_div(raw_w.0.saturating_add(1), 2), floor_div(raw_w.1.saturating_add(1), 2));
        let h = (floor_div(raw_h.0.saturating_add(1), 2), floor_div(raw_h.1.saturating_add(1), 2));
        let center = fixed_add(fixed_add(c, w), h);
        Self { a, b: bp, c, d, w, h, center }
    }

    /// 単位円の座標を箱の 28.4 固定小数点へ写す。乗算と加算は単精度で行い、それから整数へ丸める。
    fn xform(&self, point: (f32, f32)) -> (i64, i64) {
        let small = |v: i64| f32_from_i32_exact(i32::clamped(v));
        let (xn, yn) = point;
        let x = small(self.w.0) * xn + small(self.h.0) * yn;
        let y = small(self.w.1) * xn + small(self.h.1) * yn;
        fixed_add((round_fixed(x), round_fixed(y)), self.center)
    }
}

/// 整数の半分のベクトルへ掛ける 1-κ の近似。win32k は 64 ビットの積の上位 32 ビットを算術シフトで取る。
fn inset_magic(value: i64) -> i64 {
    i64::clamped(i128::from(value).saturating_mul(i128::from(ARC_INSET_MAGIC)) >> 32)
}

/// partial 象限の 3 次ベジェ 4 点を単位円上に作る。
fn partial_controls(p0: (f32, f32), a0: f32, p3: (f32, f32), a3: f32) -> [(f32, f32); 4] {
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
fn append_partial(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, p0: (f32, f32), a0: f32, p3: (f32, f32), a3: f32) {
    let [start, first, second, end] = partial_controls(p0, a0, p3, a3);
    if chain.is_empty() {
        chain.push(arcbox.xform(start));
    }
    chain.push(arcbox.xform(first));
    chain.push(arcbox.xform(second));
    chain.push(arcbox.xform(end));
}

/// 28.4 の点へベクトルを足す。32 ビットで折り返す。
const fn fixed_add(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (wrap(p.0.wrapping_add(u.0)), wrap(p.1.wrapping_add(u.1)))
}

/// 28.4 の点からベクトルを引く。32 ビットで折り返す。
const fn fixed_sub(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (wrap(p.0.wrapping_sub(u.0)), wrap(p.1.wrapping_sub(u.1)))
}

/// 全象限の 3 つの点 (2 つの制御点と終点) を整数規則で求める。
fn full_quadrant_points(arcbox: &ArcBox, w: (i64, i64), h: (i64, i64), quadrant: Quadrant) -> [(i64, i64); 3] {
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
fn append_full_quadrant(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, quadrant: Quadrant) {
    chain.extend(full_quadrant_points(arcbox, arcbox.w, arcbox.h, quadrant));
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
        return Some(Reach::Framed.ends(lo, hi));
    }
    Some((a.wrapping_sub(16), b))
}

/// Ellipse の枠の 4 つの 3 次ベジェをつないだ 13 の点 (28.4)。右端の中ほどから `turn` の向き。大きさが無ければ `None`。
#[must_use]
pub fn ellipse_frame([l, t, r, b]: [i64; 4], turn: Turn) -> Option<[(i64, i64); 13]> {
    let (fl, fr) = ellipse_axis_fixed(l, r)?;
    let (ft, fb) = ellipse_axis_fixed(t, b)?;
    let vx = fr.wrapping_sub(fl);
    let vy = fb.wrapping_sub(ft);
    let cx = fl.wrapping_add(vx.checked_div(2).unwrap_or(0));
    let cy = ft.wrapping_add(vy.checked_div(2).unwrap_or(0));
    let dx = i32::clamped(ellipse_signed_inset(i64::from(vx), false));
    let dy = i32::clamped(ellipse_signed_inset(i64::from(vy), turn == Turn::Counterclockwise));
    let xp = fr.wrapping_sub(dx);
    let xm = fl.wrapping_add(dx);
    let ym = ft.wrapping_add(dy);
    let yp = fb.wrapping_sub(dy);
    let points = [(fr, cy), (fr, ym), (xp, ft), (cx, ft), (xm, ft), (fl, ym), (fl, cy), (fl, yp), (xm, fb), (cx, fb), (xp, fb), (fr, yp), (fr, cy)];
    Some(points.map(|(x, y)| {
        let y = match turn {
            Turn::Counterclockwise => y,
            Turn::Clockwise => ft.wrapping_add(fb).wrapping_sub(y),
        };
        (i64::from(x), i64::from(y))
    }))
}

/// 塗る楕円 ([`Reach::Filled`]) の輪郭を 28.4 固定小数点で平坦化する。
///
/// # 契約
/// - 後: 右端の中ほどから反時計回りの閉じた折れ線 @test(the_ellipses_match_windows_at_every_measured_size)
#[must_use]
pub fn filled_ellipse(corners: [i64; 4]) -> Vec<(i64, i64)> {
    bezier::chain(&unframed_ellipse(corners, Turn::Counterclockwise))
}

/// 枠を引かない楕円 ([`Reach::Filled`]) の 4 つの 3 次ベジェをつないだ 13 の点 (28.4)。右端の中ほどから `turn` の向き。
#[must_use]
pub fn unframed_ellipse(corners: [i64; 4], turn: Turn) -> Vec<(i64, i64)> {
    let arcbox = ArcBox::new(Reach::Filled, corners, turn);
    let mut controls = Vec::from([fixed_add(arcbox.d, arcbox.h)]);
    for quadrant in [Quadrant::First, Quadrant::Second, Quadrant::Third, Quadrant::Fourth] {
        append_full_quadrant(&mut controls, &arcbox, quadrant);
    }
    controls
}

/// RoundRect の 4 つの角の 3 次ベジェ (28.4)。右の辺の端から `turn` の向きに並び、角の間は直線で結ぶ。角は win32k の直径から半径への単精度の換算と最も近い固定小数点への丸めを使う。
#[must_use]
pub fn round_corners(extent: Reach, [l, t, r, b]: [i64; 4], corner: (i32, i32), turn: Turn) -> [[(i64, i64); 4]; 4] {
    let arcbox = ArcBox::new(extent, [l, t, r, b], turn);
    let (il, it, ir, ib) = (wrap_i32(l), wrap_i32(t), wrap_i32(r), wrap_i32(b));
    let half_w = ef_half_diff(ir, il);
    let half_h = ef_half_diff(ib, it);
    let flat = half_w == 0.0 || half_h == 0.0;
    let scale = |value: i32, half: f32| {
        if flat {
            0.0
        } else {
            let magnitude = value.checked_neg().unwrap_or(i32::MAX).unsigned_abs();
            let ratio = f32_from_i32_exact(i32::clamped(magnitude)) / half;
            if ratio > 2.0 { 1.0 } else { ratio * 0.5 }
        }
    };
    let sx = scale(corner.0, half_w);
    let sy = scale(corner.1, half_h);
    let small = |v: i64| f32_from_i32_exact(i32::clamped(v));
    let rounded = |v: f32| round_fixed(v);
    let w = (rounded(small(arcbox.w.0) * sx), rounded(small(arcbox.w.1) * sx));
    let h = (rounded(small(arcbox.h.0) * sy), rounded(small(arcbox.h.1) * sy));
    let corner = |start: (i64, i64), quadrant: Quadrant| {
        let [c1, c2, end] = full_quadrant_points(&arcbox, w, h, quadrant);
        [start, c1, c2, end]
    };
    [
        corner(fixed_sub(arcbox.a, h), Quadrant::First),
        corner(fixed_add(arcbox.b, w), Quadrant::Second),
        corner(fixed_add(arcbox.c, h), Quadrant::Third),
        corner(fixed_sub(arcbox.d, w), Quadrant::Fourth),
    ]
}

/// 弧の 28.4 固定小数点の制御点と中心。
pub struct ArcGeometry {
    /// 3n+1 個の 3 次ベジェ制御点。
    pub controls: Vec<(i64, i64)>,
    /// 楕円の中心 (28.4)。Pie の半径の行先。
    pub center: (i64, i64),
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

/// 中心 `(x, y)`、半径 `radius` の円の、`start` 度から `sweep` 度の弧の制御点 (win32kfull の AngleArc、kikizake の
/// GDI.PATH.ANGLEARC)。正の `sweep` は反時計回りで、一周を越えた分は 8 周まで重ねて回る。箱の端の画素が 32 ビットに入らなければ `None` で、28.4 にすると 32 ビットに入らない端は折り返す。
///
/// # 契約
/// - 後: 3n+1 個の点で、最初の点が弧の始まり @test(super::figure::tests::angle_arcs_match_the_measured_paths)
#[must_use]
pub fn angle_arc((x, y): (i64, i64), radius: i64, start: f32, sweep: f32) -> Option<Vec<(i64, i64)>> {
    /// 弧の角度の表の範囲。越えた角度は、単位円の点から取り直す。
    const TABLE: std::ops::RangeInclusive<f32> = -3600.0..=3600.0;
    let fixed = |edge: i64| i32::try_from(edge).ok().map(|edge| i64::from(edge.wrapping_mul(16)));
    let (left, right) = (fixed(x.saturating_sub(radius))?, fixed(x.saturating_add(radius))?);
    let (top, bottom) = (fixed(y.saturating_sub(radius))?, fixed(y.saturating_add(radius))?);
    let (arcbox, mut a0, sweep) = if sweep < 0.0 {
        (ArcBox::around([left, bottom, right, top]), -start, -sweep)
    } else {
        (ArcBox::around([left, top, right, bottom]), start, sweep)
    };
    let quarters = trunc_i32(sweep * (1.0 / 90.0));
    let turns = floor_div(quarters, 4).min(8);
    let mut quarters = quarters;
    let mut a1 = a0 + sweep;
    let reach = a1 - a0;
    let point = if reach != 0.0 && reach < FP_3_0 { cos_sin_precise } else { cos_sin };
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
    append_arc(&mut controls, &arcbox, from, to, over != 0);
    for _ in 0..turns {
        append_arc(&mut controls, &arcbox, to, from, over != 3);
        append_arc(&mut controls, &arcbox, from, to, over != 0);
    }
    Some(controls)
}

/// 矩形 `[l, t, r, b]` (順の正しいもの) の楕円の、径の点 `start` から `end` までの `turn` の向きの弧 (win32k の bPartialArc)。
#[must_use]
pub fn arc_geometry([l, t, r, b]: [i64; 4], start: (i64, i64), end: (i64, i64), turn: Turn, reach: Reach) -> ArcGeometry {
    let arcbox = ArcBox::new(reach, [l, t, r, b], turn);
    let (t, b) = match turn {
        Turn::Counterclockwise => (t, b),
        Turn::Clockwise => (b, t),
    };
    let (a0, q0) = radial_angle(l, t, r, b, start);
    let (a1, q1) = radial_angle(l, t, r, b, end);
    let precise = a0 != a1 && (a1 - a0).abs() < FP_3_0;
    let (v0, v1) = if precise {
        (cos_sin_precise(a0), cos_sin_precise(a1))
    } else {
        (cos_sin(a0), cos_sin(a1))
    };
    let mut controls = Vec::new();
    append_arc(&mut controls, &arcbox, (v0, a0, q0), (v1, a1, q1), q0 != q1 || a1 <= a0);
    ArcGeometry { controls, center: arcbox.center }
}

#[cfg(kani)]
mod proofs;
