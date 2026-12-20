//! 楕円の弧の幾何。win32k の角度表・3 次ベジェ・28.4 固定小数点の規則。
//!
//! ここでは画素を書かず、弧の制御点と平坦化した点を返す。描画は `draw` が行う。

use sake_cpu::integer::{low_i32, saturating_i32_from_i64, saturating_i32_from_i128, saturating_i64_from_i128};

use super::draw::bezier_flatten_hfd;
use crate::end::End;
use crate::win::state;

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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `First`→`Second`→`Third`→`Fourth`→`First`
    const fn next(self) -> Quadrant {
        match self {
            Quadrant::First => Quadrant::Second,
            Quadrant::Second => Quadrant::Third,
            Quadrant::Third => Quadrant::Fourth,
            Quadrant::Fourth => Quadrant::First,
        }
    }

    /// 象限の始まりの角度 (度)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 0、90、180、270
    const fn start_angle(self) -> f32 {
        match self {
            Quadrant::First => 0.0,
            Quadrant::Second => 90.0,
            Quadrant::Third => 180.0,
            Quadrant::Fourth => 270.0,
        }
    }

    /// 象限の始まりの単位ベクトル `(cos,sin)`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: (1,0)、(0,1)、(-1,0)、(0,-1)
    const fn axis(self) -> (f32, f32) {
        match self {
            Quadrant::First => (1.0, 0.0),
            Quadrant::Second => (0.0, 1.0),
            Quadrant::Third => (-1.0, 0.0),
            Quadrant::Fourth => (0.0, -1.0),
        }
    }

    /// vArctan の八分位 (下位 2 ビットが基の向き、4 が対角を越えた印) の象限。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 八分位の下位 2 ビットが 0 なら `First`、1 なら `Second`、2 なら `Fourth`、3 なら `Third`
    ///
    /// 篩型で絞らない: 下位 2 ビットだけを読むので、八分位は u32 の全ての値をとってよい
    const fn of_octant(octant: u32) -> Quadrant {
        match octant & 3 {
            0 => Quadrant::First,
            1 => Quadrant::Second,
            2 => Quadrant::Fourth,
            _ => Quadrant::Third,
        }
    }

    /// 反時計回りの番号。回転数の引き算だけに使い、象限の値そのものは番号で持たない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `First` は 0、`Second` は 1、`Third` は 2、`Fourth` は 3
    const fn index(self) -> i32 {
        match self {
            Quadrant::First => 0,
            Quadrant::Second => 1,
            Quadrant::Third => 2,
            Quadrant::Fourth => 3,
        }
    }
}
/// 全象限の制御点を整数計算で寄せる係数 (1 - κ) の上位 32 ビット。
const ARC_INSET_MAGIC: i64 = 0x729d_7775;

/// i32 を IEEE 単精度へ写す。cvtdq2ps と同じく最も近い値へ偶数丸めする (Rust の `as` は使えない)。
///
/// # 契約
/// - 前: なし
/// - 後: `value` に最も近い単精度の値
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
///
/// # 契約
/// - 前: なし
/// - 後: 値が負なら真。-0 は偽
fn negative(value: f32) -> bool {
    value.is_sign_negative() && value != 0.0
}

/// 表の番号を取る整数への切り捨て。win32k の EFLOAT の変換と同じく 0 へ向かって切る。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の小数部を除いた整数。範囲外なら 0
fn trunc_i32(value: f32) -> i32 {
    trunc_f32_exact(value)
}

/// 単精度の小数部を除いた整数。ビット列から仮数をずらして求める。
///
/// # 契約
/// - 前: `value` は有限で、角度表の番号の範囲
/// - 後: 0 へ向かって切り捨てた整数。31 ビットを超えるなら飽和する
fn trunc_f32_exact(value: f32) -> i32 {
    let bits = value.to_bits();
    let exponent = bits.checked_shr(23).unwrap_or(0) & 0xff;
    if exponent < 127 {
        return 0;
    }
    let power = exponent.saturating_sub(127);
    let mantissa = (bits & 0x007f_ffff) | 0x0080_0000;
    let magnitude = if power >= 31 {
        i32::MAX
    } else if power <= 23 {
        mantissa.wrapping_shr(23u32.saturating_sub(power)).cast_signed()
    } else {
        saturating_i32_from_i64(i64::from(mantissa).wrapping_shl(power.saturating_sub(23)))
    };
    if value.is_sign_negative() { magnitude.saturating_neg() } else { magnitude }
}

/// `value` から切り捨てた整数を引いた小数部。引き算は単精度。
///
/// # 契約
/// - 前: なし
/// - 後: `value - trunc(value)` の単精度の値
fn fraction(value: f32) -> f32 {
    value - f32_from_i32_exact(trunc_i32(value))
}

/// win32kbase の efSin。角度を 32 等分の正弦表で線形に補間する。
///
/// # 契約
/// - 前: `degrees` は度数
/// - 後: win32k の表による正弦。全ての中間計算は単精度
fn ef_sin(degrees: f32) -> f32 {
    let neg = negative(degrees);
    let magnitude = if neg { -degrees } else { degrees };
    let scaled = magnitude * FP_SINE_FACTOR;
    let index_float = trunc_i32(scaled);
    let frac = fraction(scaled);
    let quadrant = index_float.checked_shr(5).unwrap_or(0);
    let index = crate::guest::host_len((index_float & 31).cast_unsigned());
    let mut sign = if neg { 1 } else { 0 };
    let positive_sign = if neg { 0 } else { 1 };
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
///
/// # 契約
/// - 前: `degrees` は度数
/// - 後: win32k の表による余弦。全ての中間計算は単精度
fn ef_cos(degrees: f32) -> f32 {
    ef_sin(degrees + 90.0)
}

/// win32kfull の vCosSin が並べる `(cos, sin)`。
///
/// # 契約
/// - 前: `degrees` は度数
/// - 後: 単位円上の `(cos, sin)` を win32k の表で求めた値
fn cos_sin(degrees: f32) -> (f32, f32) {
    (ef_cos(degrees), ef_sin(degrees))
}

/// 3 度未満の弧で使う Taylor 級数の余弦・正弦。win32kfull 0x14032d618 の逐次単精度の規則。
///
/// # 契約
/// - 前: `degrees` は度数
/// - 後: 単位円上の `(cos, sin)`。級数は 12 次まで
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
///
/// # 契約
/// - 前: `x` と `y` は楕円の半径で割った方向 (両方 0 でもよい)
/// - 後: 角度と象限
fn v_arctan(x: f32, y: f32) -> (f32, Quadrant) {
    let mut ax = x;
    let mut ay = y;
    let base;
    let mut octant: u32;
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
    let at = crate::guest::host_len(index.cast_unsigned());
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
///
/// # 契約
/// - 前: `a` と `b` は装置の座標
/// - 後: `(a-b)/2` の単精度の値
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
///
/// # 契約
/// - 前: なし
/// - 後: 32 ビットで折り返した値
fn wrap_i32(value: i64) -> i32 {
    low_i32(value)
}

/// 径の端点から win32k の角度と象限を求める。矩形は API の右と下をそのまま使う (走査の箱の -1 とは違う)。
///
/// # 契約
/// - 前: `(l,t,r,b)` は装置の矩形、`point` は径の上の点
/// - 後: 中心からの方向の角度と象限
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
///
/// # 契約
/// - 前: なし
/// - 後: 最も近い整数。ちょうど半分は 0 から遠い側
fn round_fixed(value: f32) -> i64 {
    let magnitude = value.abs();
    let whole = trunc_f32_exact(magnitude);
    let frac = magnitude - f32_from_i32_exact(whole);
    let rounded = if frac >= 0.5 { whole.saturating_add(1) } else { whole };
    let rounded = i64::from(rounded);
    if value < 0.0 { rounded.saturating_neg() } else { rounded }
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
    /// API の矩形から win32k の EBOX を作る。右と下の画素は箱に入らない。
    ///
    /// # 契約
    /// - 前: `(l,t,r,b)` は装置の座標
    /// - 後: 28.4 の角と半分のベクトルと中心
    fn new(l: i64, t: i64, r: i64, b: i64) -> Self {
        let rr = r.saturating_sub(1).saturating_mul(16);
        let bb = b.saturating_sub(1).saturating_mul(16);
        let ll = l.saturating_mul(16);
        let tt = t.saturating_mul(16);
        let a = (rr, tt);
        let bp = (ll, tt);
        let c = (ll, bb);
        let d = (rr, bb);
        let raw_w = (a.0.saturating_sub(bp.0), a.1.saturating_sub(bp.1));
        let raw_h = (bp.0.saturating_sub(c.0), bp.1.saturating_sub(c.1));
        let w = ((raw_w.0.saturating_add(1)).div_euclid(2), (raw_w.1.saturating_add(1)).div_euclid(2));
        let h = ((raw_h.0.saturating_add(1)).div_euclid(2), (raw_h.1.saturating_add(1)).div_euclid(2));
        let center = (c.0.saturating_add(w.0).saturating_add(h.0), c.1.saturating_add(w.1).saturating_add(h.1));
        Self { a, b: bp, c, d, w, h, center }
    }

    /// 28.4 の角から直接作る — AngleArc の円の箱 (排他の端の調整は無い)。
    ///
    /// # 契約
    /// - 前: `fr`/`fl` は左右、`tt`/`bb` は上下の 28.4 の座標
    /// - 後: 角と半分のベクトルと中心
    fn from_fix(fr: i32, tt: i32, fl: i32, bb: i32) -> Self {
        let (rr, ll) = (i64::from(fr), i64::from(fl));
        let (tt, bb) = (i64::from(tt), i64::from(bb));
        let a = (rr, tt);
        let bp = (ll, tt);
        let c = (ll, bb);
        let d = (rr, bb);
        let raw_w = (a.0.wrapping_sub(bp.0), a.1.wrapping_sub(bp.1));
        let raw_h = (bp.0.wrapping_sub(c.0), bp.1.wrapping_sub(c.1));
        let w = (raw_w.0.wrapping_add(1) >> 1, raw_w.1.wrapping_add(1) >> 1);
        let h = (raw_h.0.wrapping_add(1) >> 1, raw_h.1.wrapping_add(1) >> 1);
        let center = (c.0.wrapping_add(w.0).wrapping_add(h.0), c.1.wrapping_add(w.1).wrapping_add(h.1));
        Self { a, b: bp, c, d, w, h, center }
    }

    /// 単位円の座標を箱の 28.4 固定小数点へ写す。乗算と加算は単精度で行い、それから整数へ丸める。
    ///
    /// # 契約
    /// - 前: `(x,y)` は単位円の座標
    /// - 後: 箱へ写した 28.4 の座標
    fn xform(&self, point: (f32, f32)) -> (i64, i64) {
        let small = |v: i64| f32_from_i32_exact(saturating_i32_from_i64(v));
        let (xn, yn) = point;
        let x = small(self.w.0) * xn + small(self.h.0) * yn;
        let y = small(self.w.1) * xn + small(self.h.1) * yn;
        (round_fixed(x).saturating_add(self.center.0), round_fixed(y).saturating_add(self.center.1))
    }
}

/// 整数の半分のベクトルへ掛ける 1-κ の近似。win32k は 64 ビットの積の上位 32 ビットを算術シフトで取る。
///
/// # 契約
/// - 前: なし
/// - 後: `(value * 0x729d7775) >> 32` (算術シフト)
fn inset_magic(value: i64) -> i64 {
    saturating_i64_from_i128(i128::from(value).saturating_mul(i128::from(ARC_INSET_MAGIC)) >> 32)
}

/// partial 象限の 3 次ベジェ 4 点を単位円上に作る。
///
/// # 契約
/// - 前: `p0` と `p3` は `(cos,sin)`、`a0` と `a3` はその角度
/// - 後: 始点・2 つの制御点・終点。端点がほぼ同じ方向なら縮退した 4 点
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
///
/// # 契約
/// - 前: `chain` は 3n+1 個の制御点
/// - 後: 4 点のベジェを固定小数点で足した列
/// - 変える: chain
fn append_partial(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, p0: (f32, f32), a0: f32, p3: (f32, f32), a3: f32) {
    let [start, first, second, end] = partial_controls(p0, a0, p3, a3);
    if chain.is_empty() {
        chain.push(arcbox.xform(start));
    }
    chain.push(arcbox.xform(first));
    chain.push(arcbox.xform(second));
    chain.push(arcbox.xform(end));
}

/// 28.4 の点へベクトルを足す。
///
/// # 契約
/// - 前: なし
/// - 後: 成分ごとの和。あふれは飽和する
/// - 変える: なし
fn fixed_add(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (p.0.saturating_add(u.0), p.1.saturating_add(u.1))
}

/// 28.4 の点からベクトルを引く。
///
/// # 契約
/// - 前: なし
/// - 後: 成分ごとの差。あふれは飽和する
/// - 変える: なし
fn fixed_sub(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (p.0.saturating_sub(u.0), p.1.saturating_sub(u.1))
}

/// 全象限の 3 つの点 (2 つの制御点と終点) を整数規則で求める。
///
/// # 契約
/// - 前: `w` と `h` はこの象限の楕円の半分のベクトル
/// - 後: 反時計回りの象限 `quadrant` の 3 点
/// - 変える: なし
fn full_quadrant_points(arcbox: &ArcBox, w: (i64, i64), h: (i64, i64), quadrant: Quadrant) -> [(i64, i64); 3] {
    full_quadrant_points_dir(arcbox, w, h, quadrant, false)
}

/// `cw` が立つと鉛直の magic は負めた h に掛けて符号を戻す — 時計回りの構築を逆順にたどると
/// 反時計回りの `±magic(h)` は `∓magic(-h)` になる (床の非対称で ±1 違う — 楕円の実機確定と同じ機構)。
///
/// # 契約
/// - 前: `w` と `h` はこの象限の楕円の半分のベクトル
/// - 後: 反時計回りの象限 `quadrant` の 3 点 (cw なら時計回りを逆順にした構築)
/// - 変える: なし
fn full_quadrant_points_dir(arcbox: &ArcBox, w: (i64, i64), h: (i64, i64), quadrant: Quadrant, cw: bool) -> [(i64, i64); 3] {
    let mw = (inset_magic(w.0), inset_magic(w.1));
    let mh = if cw {
        (inset_magic(h.0.wrapping_neg()).wrapping_neg(), inset_magic(h.1.wrapping_neg()).wrapping_neg())
    } else {
        (inset_magic(h.0), inset_magic(h.1))
    };
    match quadrant {
        Quadrant::First => [fixed_sub(arcbox.a, mh), fixed_sub(arcbox.a, mw), fixed_sub(arcbox.a, w)],
        Quadrant::Second => [fixed_add(arcbox.b, mw), fixed_sub(arcbox.b, mh), fixed_sub(arcbox.b, h)],
        Quadrant::Third => [fixed_add(arcbox.c, mh), fixed_add(arcbox.c, mw), fixed_add(arcbox.c, w)],
        Quadrant::Fourth => [fixed_sub(arcbox.d, mw), fixed_add(arcbox.d, mh), fixed_add(arcbox.d, h)],
    }
}

/// 全象限の 3 つの点 (2 つの制御点と終点) を整数規則で足す。
///
/// # 契約
/// - 前: `chain` の最後はこの象限の始点
/// - 後: 反時計回りの象限 `quadrant` の 3 点を足した列
/// - 変える: chain
fn append_full_quadrant(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, quadrant: Quadrant) {
    chain.extend(full_quadrant_points(arcbox, arcbox.w, arcbox.h, quadrant));
}

/// cw 版 — `full_quadrant_points_dir` に渡す。
///
/// # 契約
/// - 前: `chain` の最後はこの象限の始点
/// - 後: 象限の 3 点を足した列
/// - 変える: chain
fn append_full_quadrant_dir(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, quadrant: Quadrant, cw: bool) {
    chain.extend(full_quadrant_points_dir(arcbox, arcbox.w, arcbox.h, quadrant, cw));
}

/// 3 次ベジェ 1 区間を平坦化して `chain` へ足す。HFD の返す列は始点を含まない。
///
/// # 契約
/// - 前: `chain` の最後はベジェの始点
/// - 拒む: 32 ビットの平坦化器の届かない大きさなら `End`
/// - 後: 始点の次から終点までを足した列
/// - 変える: chain
/// - 失敗: 変えうる chain — 始点の次の途中まで足した分が残る
fn append_flat_bezier(api: &'static str, chain: &mut Vec<(i64, i64)>, controls: [(i64, i64); 4]) -> Result<(), End> {
    chain.extend(bezier_flatten_hfd(api, controls)?);
    Ok(())
}

/// 丸い矩形の輪郭の一区間 — 角の 3 次ベジェか辺の線分。
pub(super) enum RoundRectSeg {
    /// 角の 3 次ベジェの制御点 2 つと終点 (始点は前の区間の終わり)。
    Bezier([(i64, i64); 3]),
    /// 辺の終点 (始点は前の区間の終わり)。
    Line((i64, i64)),
}

/// RoundRect の輪郭の制御点を 28.4 固定小数点で作る — 平坦化せずベジェのまま返す (パスの記録用)。
/// 角は win32k の直径から半径への単精度の換算と最も近い固定小数点への丸めを使う。
///
/// # 契約
/// - 前: 座標は装置の画素。`corner` は API の楕円の直径
/// - 拒む: 失敗しない
/// - 後: 始点 (右辺の上の角の終わり) と反時計回りの区間の列。最後の区間の終点は始点と同じ位置
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn roundrect_controls_dir(l: i64, t: i64, r: i64, b: i64, corner: (i32, i32), cw: bool) -> ((i64, i64), Vec<RoundRectSeg>) {
    let arcbox = ArcBox::new(l, t, r, b);
    // 角の直径に 0 があると丸めは消えてただの矩形になる — 角の弧は出ず辺の線だけ
    // (kikizake path arcpath-25/48/90: 角 21x0 や 0x17 でも 4 点の矩形)
    if corner.0 == 0 || corner.1 == 0 {
        let _ = cw;
        return (arcbox.a, vec![
            RoundRectSeg::Line(arcbox.b),
            RoundRectSeg::Line(arcbox.c),
            RoundRectSeg::Line(arcbox.d),
        ]);
    }
    let (il, it, ir, ib) = (wrap_i32(l), wrap_i32(t), wrap_i32(r), wrap_i32(b));
    let half_w = ef_half_diff(ir, il);
    let half_h = ef_half_diff(ib, it);
    let scale = |value: i32, half: f32| {
        if half == 0.0 {
            0.0
        } else {
            let magnitude = value.checked_neg().unwrap_or(i32::MAX).unsigned_abs();
            let ratio = f32_from_i32_exact(saturating_i32_from_i64(i64::from(magnitude))) / half;
            if ratio > 2.0 { 1.0 } else { ratio * 0.5 }
        }
    };
    let sx = scale(corner.0, half_w);
    let sy = scale(corner.1, half_h);
    let small = |v: i64| f32_from_i32_exact(saturating_i32_from_i64(v));
    let rounded = |v: f32| round_fixed(v);
    let w = (rounded(small(arcbox.w.0) * sx), rounded(small(arcbox.w.1) * sx));
    let h = (rounded(small(arcbox.h.0) * sy), rounded(small(arcbox.h.1) * sy));
    let start = fixed_sub(arcbox.a, h);
    let q0 = full_quadrant_points_dir(&arcbox, w, h, Quadrant::First, cw);
    let q1 = full_quadrant_points_dir(&arcbox, w, h, Quadrant::Second, cw);
    let q2 = full_quadrant_points_dir(&arcbox, w, h, Quadrant::Third, cw);
    let q3 = full_quadrant_points_dir(&arcbox, w, h, Quadrant::Fourth, cw);
    let segments = vec![
        RoundRectSeg::Bezier(q0),
        RoundRectSeg::Line(fixed_add(arcbox.b, w)),
        RoundRectSeg::Bezier(q1),
        RoundRectSeg::Line(fixed_add(arcbox.c, h)),
        RoundRectSeg::Bezier(q2),
        RoundRectSeg::Line(fixed_sub(arcbox.d, w)),
        RoundRectSeg::Bezier(q3),
    ];
    (start, segments)
}

/// RoundRect の輪郭を 28.4 固定小数点で平坦化する。角は win32k の直径から半径への単精度の換算と最も近い固定小数点への丸めを使う。
///
/// # 契約
/// - 前: 座標は装置の画素。`corner` は API の楕円の直径
/// - 拒む: 32 ビットの平坦化器の届かない大きさなら `End`
/// - 後: 右辺の上の角の終わりから反時計回りに回る開いた折れ線 (閉路の重ねた最後の点は含まない)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn roundrect_geometry(api: &'static str, l: i64, t: i64, r: i64, b: i64, corner: (i32, i32)) -> Result<Vec<(i64, i64)>, End> {
    let (start, segments) = roundrect_controls_dir(l, t, r, b, corner, false);
    let mut chain = vec![start];
    for segment in segments {
        match segment {
            RoundRectSeg::Bezier(q) => {
                let begin = chain.last().copied().ok_or(state("丸い矩形の角"))?;
                append_flat_bezier(api, &mut chain, [begin, q[0], q[1], q[2]])?;
            }
            RoundRectSeg::Line(end) => chain.push(end),
        }
    }
    Ok(chain)
}

/// 弧の 28.4 固定小数点の制御点と中心。
pub(super) struct ArcGeometry {
    /// 3n+1 個の 3 次ベジェ制御点。
    pub(super) controls: Vec<(i64, i64)>,
    /// HFD で平坦化した弧の折れ線。最初の点を含む。
    pub(super) flattened: Vec<(i64, i64)>,
    /// 楕円の中心 (28.4)。Pie の半径の行先。
    pub(super) center: (i64, i64),
}

/// win32k の bPartialArc 相当の制御点を作り、HFD で平坦化する。
///
/// # 契約
/// - 前: 座標は装置の画素。`start` と `end` は中心から径を引く点
/// - 拒む: 32 ビットの平坦化器の届かない大きさなら `End`
/// - 後: 反時計回り (角度の増える向き) の弧の制御点と折れ線と中心
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn arc_geometry(api: &'static str, box_: (i64, i64, i64, i64), start: (i64, i64), end: (i64, i64)) -> Result<ArcGeometry, End> {
    arc_geometry_dir(api, box_, start, end, false)
}

/// 方向つきの弧の構築 — `cw` は鉛直の magic の符号を反転するだけで、径の点の解釈と象限の
/// たどりは同じ (時計回りの弧は径の点を入れ替えてこの関数を呼び逆順にたどる — pathrec)。
///
/// # 契約
/// - 前: 座標は装置の画素。`start` と `end` は中心から径を引く点
/// - 拒む: 32 ビットの平坦化器の届かない大きさなら `End`
/// - 後: 弧の制御点と折れ線と中心
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn arc_geometry_dir(api: &'static str, box_: (i64, i64, i64, i64), start: (i64, i64), end: (i64, i64), cw: bool) -> Result<ArcGeometry, End> {
    let (l, t, r, b) = box_;
    let arcbox = ArcBox::new(l, t, r, b);
    let (a0, q0) = radial_angle(l, t, r, b, start);
    let (a1, q1) = radial_angle(l, t, r, b, end);
    let precise = a0 != a1 && (a1 - a0).abs() < FP_3_0;
    let (v0, v1) = if precise {
        (cos_sin_precise(a0), cos_sin_precise(a1))
    } else {
        (cos_sin(a0), cos_sin(a1))
    };
    let mut controls = Vec::new();
    if q0 == q1 && a1 > a0 {
        append_partial(&mut controls, &arcbox, v0, a0, v1, a1);
    } else {
        let qnext = q0.next();
        let mut boundary_angle = qnext.start_angle();
        if qnext == Quadrant::First && a0 != 0.0 {
            boundary_angle = 360.0;
        }
        append_partial(&mut controls, &arcbox, v0, a0, qnext.axis(), boundary_angle);
        let mut quadrant = qnext;
        while quadrant != q1 {
            append_full_quadrant_dir(&mut controls, &arcbox, quadrant, cw);
            quadrant = quadrant.next();
        }
        let start_angle = q1.start_angle();
        // 時計回りで終点が象限の軸ちょうどに乗ると幅 0 の区画になる —— 実機は出さない
        // (kikizake path arcflat-51)。反時計回りでは出る (arcpath-2/77) —— 実機の構築は
        // 時計回りを上下に鏡写しした箱で組み立てるので、退化の出る角度が系と異なる。
        if a1 != start_angle || !cw {
            append_partial(&mut controls, &arcbox, q1.axis(), start_angle, v1, a1);
        }
    }
    let mut flattened = Vec::new();
    if let Some(&first) = controls.first() {
        flattened.push(first);
        let mut at = 0usize;
        while at.saturating_add(3) < controls.len() {
            let point = |index: usize| controls.get(index).copied().ok_or(state("弧のベジェ"));
            let q = [point(at)?, point(at.saturating_add(1))?, point(at.saturating_add(2))?, point(at.saturating_add(3))?];
            flattened.extend(bezier_flatten_hfd(api, q)?);
            at = at.saturating_add(3);
        }
    }
    Ok(ArcGeometry { controls, flattened, center: arcbox.center })
}

/// AngleArc の構築の結果 — 弧の始点 (28.4) とベジェの区画の列 (各 3 点・28.4)。
pub(super) type AngleArcShape = ((i64, i64), Vec<[(i64, i64); 3]>);

/// AngleArc の円の箱 (28.4) と掃引の構造 — kikizake のモデル (win32kfull の AngleArc) に忠実な
/// 構築。負の掃引は角度を反転し箱を上下に鏡写しして反時計回りに組み立て、最初の部分弧のあと
/// 残りの回転は終点から始点への一周と始点から終点への一周の往復で重ねる (往復の折り返しで
/// 退化した区画が生まれる — kikizake path anglearc-5/13)。
///
/// 三角は win32k の表 (大きい掃引) か級数 (3 度未満)、3600 度を超える角度は単位円の座標から
/// 逆正切で角度を引き直す。半径と座標の検査に落ちたら None (何も記録しない)。
///
/// # 契約
/// - 前: `(x, y)` は装置の円の中心、`radius` は装置の半径 (どちらも論理の整数が来る想定)
/// - 拒む: 失敗しない
/// - 後: 弧の始点 (28.4) とベジェの区画の列 (各 3 点・28.4)。構築できなければ None
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn anglearc_beziers(x: i32, y: i32, radius: u32, start: f32, sweep: f32) -> Option<AngleArcShape> {
    let rad = i32::try_from(radius).ok()?;
    let (l, t, r, b) = (x.checked_sub(rad)?, y.checked_sub(rad)?, x.checked_add(rad)?, y.checked_add(rad)?);
    // 28.4 へ — win32k の 28 ビットの座標の検査つき
    let fix = |v: i32| v.checked_mul(16).filter(|v| (-(1i64 << 31)..(1i64 << 31) - 16).contains(&i64::from(*v)));
    let (mut tt, mut bb) = (fix(t)?, fix(b)?);
    let (fl, fr) = (fix(l)?, fix(r)?);
    let (mut st, mut sw) = (start, sweep);
    if negative(sw) {
        st = -st;
        sw = -sw;
        std::mem::swap(&mut tt, &mut bb);
    }
    let arcbox = ArcBox::from_fix(fr, tt, fl, bb);
    let mut n = trunc_i32(sw * (1.0 / 90.0));
    let revs = (n >> 2).min(8);
    let mut en = st + sw;
    let d = en - st;
    let precise = d != 0.0 && d - FP_3_0 < 0.0;
    let trig = if precise { cos_sin_precise } else { cos_sin };
    let (sv, ev) = (trig(st), trig(en));
    let mut sq = unit_quadrant(sv);
    if !(-3600.0..=3600.0).contains(&st) {
        let (a, q) = v_arctan(sv.0, sv.1);
        st = a;
        sq = q;
    }
    let mut eq = unit_quadrant(ev);
    if !(-3600.0..=3600.0).contains(&en) {
        let (a, q) = v_arctan(ev.0, ev.1);
        en = a;
        eq = q;
        n = eq.index().wrapping_add(4).wrapping_sub(sq.index()) & 3;
        if n == 0 && st > en {
            n = 3;
        }
    }
    let multi = n & 3;
    let from = (sv, sq, st);
    let to = (ev, eq, en);
    let mut beziers = Vec::new();
    append_model_partial(&arcbox, &mut beziers, from, to, multi != 0);
    for _ in 0..revs {
        append_model_partial(&arcbox, &mut beziers, to, from, 3i32.wrapping_sub(multi) != 0);
        append_model_partial(&arcbox, &mut beziers, from, to, multi != 0);
    }
    Some((arcbox.xform(sv), beziers))
}

/// 単位円の座標の象限 — AngleArc の規則 (x > 0 かつ y >= 0 が 0、反時計回り)。
///
/// # 契約
/// - 前: `p` は単位円の `(cos, sin)`
/// - 後: 象限 0 から 3
fn unit_quadrant(p: (f32, f32)) -> Quadrant {
    if negative(p.1) {
        if negative(p.0) { Quadrant::Third } else { Quadrant::Fourth }
    } else if negative(p.0) || p.0 == 0.0 {
        if p.1 == 0.0 { Quadrant::Third } else { Quadrant::Second }
    } else {
        Quadrant::First
    }
}

/// 部分弧をモデルの規則で足す — multi なら次の軸までの部分・全象限・軸からの部分に分け、
/// そうでなければ始点から終点への 1 区画。区画は 3 点 (2 制御点と終点)。
///
/// # 契約
/// - 前: `s` と `e` は `(単位円の座標, 象限, 角度)`
/// - 後: 区画を足した列
/// - 変える: out
fn append_model_partial(arcbox: &ArcBox, out: &mut Vec<[(i64, i64); 3]>, s: ((f32, f32), Quadrant, f32), e: ((f32, f32), Quadrant, f32), multi: bool) {
    if !multi {
        out.push(model_part(arcbox, s.0, s.2, e.0, e.2));
        return;
    }
    let mut q = s.1.next();
    let (u, d) = (q.axis(), q.start_angle());
    out.push(model_part(arcbox, s.0, s.2, u, d));
    while q != e.1 {
        out.push(model_quarter(arcbox, q));
        q = q.next();
    }
    let (u, d) = (e.1.axis(), e.1.start_angle());
    out.push(model_part(arcbox, u, d, e.0, e.2));
}

/// 1 区画のベジェ — 端点がほぼ同じ方向なら退化。制御点は単位円で接線に沿って組み立てて
/// 箱に写す (kikizake path anglearc の構造)。
///
/// # 契約
/// - 前: `s` と `e` は単位円の座標、`a0` と `a1` はその角度
/// - 後: 2 制御点と終点 (28.4)
fn model_part(arcbox: &ArcBox, s: (f32, f32), a0: f32, e: (f32, f32), a1: f32) -> [(i64, i64); 3] {
    let cross = s.0 * e.1 - s.1 * e.0;
    let across = cross.abs();
    let (p1, p2) = if across <= FP_EPSILON {
        (s, e)
    } else {
        let tx = (e.1 - s.1) / across;
        let ty = (s.0 - e.0) / across;
        let cosine = ef_cos((a1 - a0) * 0.5).abs();
        let k = FP_4DIV3 * cosine / (cosine + 1.0);
        let m = 1.0 - k;
        let (kx, ky) = (k * tx, k * ty);
        ((m * s.0 + kx, m * s.1 + ky), (m * e.0 + kx, m * e.1 + ky))
    };
    [arcbox.xform(p1), arcbox.xform(p2), arcbox.xform(e)]
}

/// 全象限のベジェ 3 点 — 整数の magic 規則。
///
/// # 契約
/// - 前: `quadrant` は 0 から 3
/// - 後: 2 制御点と終点 (28.4)
fn model_quarter(arcbox: &ArcBox, quadrant: Quadrant) -> [(i64, i64); 3] {
    full_quadrant_points(arcbox, arcbox.w, arcbox.h, quadrant)
}

/// v(7 - 4√2)/q の床 (v >= 0, q > 0) — ベジェの制御点の入れ子 (1 - 4/3(√2 - 1))。
/// 無理数の厳密な床: s = √(32v²) は v > 0 で無理数、N = 7v - isqrt(32v²) とすると
/// 7v - s は (N-1, N) に入り q の倍数を含まないので床は (N-1) のもの (kikizake path
/// ellipsebig 系列 — 0.5522847498 の近似は大きい箱で 1 画素狂う)。
///
/// # 契約
/// - 前: `v` >= 0, `q` > 0
/// - 後: 入れ子の整数
pub(super) fn inset_floor(v: i32, q: i32) -> i32 {
    if v <= 0 || q <= 0 {
        return 0;
    }
    let v = i128::from(v);
    let n = v.saturating_mul(7).saturating_sub(v.saturating_mul(v).saturating_mul(32).isqrt());
    saturating_i32_from_i128(n.saturating_sub(1).div_euclid(i128::from(q)))
}

/// 切り上げ — 床に 1 を足す (値は無理数) ただし 0 では 0。
///
/// # 契約
/// - 前: `v` >= 0, `q` > 0
/// - 後: 入れ子の整数の切り上げ
pub(super) fn inset_ceil(v: i32, q: i32) -> i32 {
    inset_floor(v, q).saturating_add(i32::from(v > 0))
}

/// 符号つきの入れ子 — 負の幅 (32 ビットの折り返し) は折り返して戻す。
///
/// # 契約
/// - 前: `v` は箱の辺 (符号つき)
/// - 後: v(7 - 4√2)/6 の床か (`up` なら) 切り上げ
fn signed_inset(v: i32, up: bool) -> i32 {
    let floor = if v >= 0 {
        inset_floor(v, 6)
    } else {
        inset_floor(v.saturating_neg(), 6).saturating_add(1).saturating_neg()
    };
    floor.saturating_add(i32::from(up && v != 0))
}

/// Ellipse の箱の 1 軸 — 両端を 16 倍して 32 ビットに折り返し、幅 W = 16hi - 16lo を
/// 32 ビットで引く。W > 0 なら (16lo, 16hi - 16)、W < 0 なら (16lo - 16, 16hi)、
/// W が 0 か -2^31 なら None (図を記録しない — kikizake path ellipseedge/bigpx/wrap)。
///
/// # 契約
/// - 前: `lo` <= `hi` は整列した論理の端
/// - 拒む: 失敗しない
/// - 後: 28.4 の箱の両端か None
/// - 変える: なし
/// - 失敗: 何も変えない
fn ellipse_axis(lo: i32, hi: i32) -> Option<(i32, i32)> {
    let (a, b) = (lo.wrapping_mul(16), hi.wrapping_mul(16));
    let w = b.wrapping_sub(a);
    match w {
        0 | i32::MIN => None,
        w if w > 0 => Some((a, b.wrapping_sub(16))),
        _ => Some((a.wrapping_sub(16), b)),
    }
}

/// Ellipse の 13 点 (28.4) — 中央の行の右端から 4 つの象限。win32k の算術は 32 ビットで
/// 折り返す (kikizake path ellipsebig/edge/wrap — 中心は近い端に幅の半分 (切り捨て) を足す)。
/// cw なら鉛直を鏡写しする。箱が図を持たなければ None。
///
/// # 契約
/// - 前: `l` <= `r`, `t` <= `bt` は整列した論理の箱
/// - 拒む: 失敗しない
/// - 後: 13 点 (最初と最後は同じ) か None
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn ellipse_points_model(l: i32, t: i32, r: i32, bt: i32, cw: bool) -> Option<[(i32, i32); 13]> {
    let ((fl, fr), (ft, fb)) = (ellipse_axis(l, r)?, ellipse_axis(t, bt)?);
    let (vx, vy) = (fr.wrapping_sub(fl), fb.wrapping_sub(ft));
    let (cx, cy) = (fl.wrapping_add(vx / 2), ft.wrapping_add(vy / 2));
    // 制御点の入れ子 — 半分の軸の係数は全軸の 1/6
    let (dx, dy) = (signed_inset(vx, false), signed_inset(vy, !cw));
    let (xp, xm, ym, yp) = (fr.wrapping_sub(dx), fl.wrapping_add(dx), ft.wrapping_add(dy), fb.wrapping_sub(dy));
    let mut c = [
        (fr, cy), (fr, ym), (xp, ft), (cx, ft), (xm, ft), (fl, ym), (fl, cy),
        (fl, yp), (xm, fb), (cx, fb), (xp, fb), (fr, yp), (fr, cy),
    ];
    if cw {
        for q in c.iter_mut() {
            q.1 = ft.wrapping_add(fb).wrapping_sub(q.1);
        }
    }
    Some(c)
}
