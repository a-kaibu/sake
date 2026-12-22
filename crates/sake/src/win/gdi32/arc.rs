//! 楕円の弧の幾何。win32k の角度表・3 次ベジェ・28.4 固定小数点の規則。
//!
//! ここでは画素を書かず、弧の制御点と平坦化した点を返す。描画は `draw` が行う。
use crate::win::division::floor_div;

use super::draw::{bezier_flatten_hfd, flatten_polybezier};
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
    /// - 後: 八分位の下位 2 ビットが 0 なら `First`、1 なら `Second`、2 なら `Fourth`、3 なら `Third`
    ///
    /// 篩型で絞らない: 下位 2 ビットだけを読むので、八分位は u32 の全ての値をとってよい
    #[flux_rs::sig(fn(u32) -> Quadrant)]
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
///
/// # 契約
/// - 後: `value` に最も近い単精度の値
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32) -> f32)]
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
/// - 後: 値が負なら真。-0 は偽
fn negative(value: f32) -> bool {
    value.is_sign_negative() && value != 0.0
}

/// 表の番号を取る整数への切り捨て。win32k の EFLOAT の変換と同じく 0 へ向かって切る。
///
/// # 契約
/// - 後: `value` の小数部を除いた整数。範囲外なら 0
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(f32) -> i32)]
fn trunc_i32(value: f32) -> i32 {
    trunc_f32_exact(value)
}

/// 単精度の小数部を除いた整数。ビット列から仮数をずらして求める。
///
/// # 契約
/// - 前: `value` は有限で、角度表の番号の範囲
/// - 後: 0 へ向かって切り捨てた整数。31 ビットを超えるなら飽和する
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(f32) -> i32)]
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
        i32::try_from(mantissa.checked_shr(23u32.saturating_sub(power)).unwrap_or(0)).unwrap_or(i32::MAX)
    } else {
        i32::try_from(mantissa.checked_shl(power.saturating_sub(23)).unwrap_or(0)).unwrap_or(i32::MAX)
    };
    if value.is_sign_negative() { magnitude.saturating_neg() } else { magnitude }
}

/// `value` から切り捨てた整数を引いた小数部。引き算は単精度。
///
/// # 契約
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
    let index = crate::guest::host_len((index_float & 31).unsigned_abs());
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
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(f32, f32) -> (f32, Quadrant))]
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
    let at = crate::guest::host_len(index.unsigned_abs());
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
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32, i32) -> f32)]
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
/// - 後: 32 ビットで折り返した値
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64) -> i32)]
pub(super) const fn wrap_i32(value: i64) -> i32 {
    let [b0, b1, b2, b3, ..] = value.to_le_bytes();
    i32::from_le_bytes([b0, b1, b2, b3])
}

/// 径の端点から win32k の角度と象限を求める。矩形は API の右と下をそのまま使う (走査の箱の -1 とは違う)。
///
/// # 契約
/// - 前: `(l,t,r,b)` は装置の矩形、`point` は径の上の点
/// - 後: 中心からの方向の角度と象限
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64, i64, i64, (i64, i64)) -> (f32, Quadrant))]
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
/// - 後: 最も近い整数。ちょうど半分は 0 から遠い側
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(f32) -> i64)]
fn round_fixed(value: f32) -> i64 {
    let magnitude = value.abs();
    let whole = trunc_f32_exact(magnitude);
    let frac = magnitude - f32_from_i32_exact(whole);
    let rounded = if frac >= 0.5 { whole.saturating_add(1) } else { whole };
    let rounded = i64::from(rounded);
    if value < 0.0 { rounded.saturating_neg() } else { rounded }
}

/// 楕円と丸い角の矩形の形を作る箱の、矩形からの取り方 (guest/roundrgn.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Extent {
    /// 枠を引く図形: 左上の画素から右下の画素まで。
    Framed,
    /// 領域と、枠を引かない図形: 左上は一画素の 4 分の 1 外側、右下は [`Extent::Framed`] より一画素の 4 分の 3 内側。
    Filled,
}

impl Extent {
    /// 一つの軸の `[lo, hi)` の画素の、28.4 固定小数点の両端 (32 ビットで折り返す)。
    ///
    /// # 契約
    /// - 後: `Framed` は `16 lo` と `16 hi - 16`、`Filled` は `16 lo - 4` と `16 hi - 28` @kani(gdi_extent_ends) @test(sake::guests roundrgn::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 座標はどの値でも (証明 gdi_extent_ends が全ての値を確かめる)
    #[flux_rs::spec(fn(Self, i32, i32) -> (i32, i32))]
    pub(super) const fn ends(self, lo: i32, hi: i32) -> (i32, i32) {
        let (lo, hi) = (lo.wrapping_mul(16), hi.wrapping_mul(16));
        match self {
            Extent::Framed => (lo, hi.wrapping_sub(16)),
            Extent::Filled => (lo.wrapping_sub(4), hi.wrapping_sub(28)),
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
    /// API の矩形から win32k の EBOX を作る。右と下の画素は箱に入らない。
    ///
    /// # 契約
    /// - 前: `(l,t,r,b)` は装置の座標
    /// - 後: `extent` の取り方の 28.4 の角と半分のベクトルと中心
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Extent, i64, i64, i64, i64) -> Self)]
    fn new(extent: Extent, l: i64, t: i64, r: i64, b: i64) -> Self {
        let (ll, rr) = extent.ends(wrap_i32(l), wrap_i32(r));
        let (tt, bb) = extent.ends(wrap_i32(t), wrap_i32(b));
        let (ll, rr, tt, bb) = (i64::from(ll), i64::from(rr), i64::from(tt), i64::from(bb));
        let a = (rr, tt);
        let bp = (ll, tt);
        let c = (ll, bb);
        let d = (rr, bb);
        let raw_w = (a.0.saturating_sub(bp.0), a.1.saturating_sub(bp.1));
        let raw_h = (bp.0.saturating_sub(c.0), bp.1.saturating_sub(c.1));
        let w = (floor_div(raw_w.0.saturating_add(1), 2), floor_div(raw_w.1.saturating_add(1), 2));
        let h = (floor_div(raw_h.0.saturating_add(1), 2), floor_div(raw_h.1.saturating_add(1), 2));
        let center = (c.0.saturating_add(w.0).saturating_add(h.0), c.1.saturating_add(w.1).saturating_add(h.1));
        Self { a, b: bp, c, d, w, h, center }
    }

    /// 単位円の座標を箱の 28.4 固定小数点へ写す。乗算と加算は単精度で行い、それから整数へ丸める。
    ///
    /// # 契約
    /// - 前: `(x,y)` は単位円の座標
    /// - 後: 箱へ写した 28.4 の座標
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, (f32, f32)) -> (i64, i64))]
    fn xform(&self, point: (f32, f32)) -> (i64, i64) {
        let small = |v: i64| f32_from_i32_exact(i32::try_from(v).unwrap_or(i32::MAX));
        let (xn, yn) = point;
        let x = small(self.w.0) * xn + small(self.h.0) * yn;
        let y = small(self.w.1) * xn + small(self.h.1) * yn;
        (round_fixed(x).saturating_add(self.center.0), round_fixed(y).saturating_add(self.center.1))
    }
}

/// 整数の半分のベクトルへ掛ける 1-κ の近似。win32k は 64 ビットの積の上位 32 ビットを算術シフトで取る。
///
/// # 契約
/// - 後: `(value * 0x729d7775) >> 32` (算術シフト)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64) -> i64)]
fn inset_magic(value: i64) -> i64 {
    i64::try_from(i128::from(value).saturating_mul(i128::from(ARC_INSET_MAGIC)) >> 32).unwrap_or(0)
}

/// partial 象限の 3 次ベジェ 4 点を単位円上に作る。
///
/// # 契約
/// - 前: `p0` と `p3` は `(cos,sin)`、`a0` と `a3` はその角度
/// - 後: 始点・2 つの制御点・終点。端点がほぼ同じ方向なら縮退した 4 点
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn((f32, f32), f32, (f32, f32), f32) -> [(f32, f32); 4])]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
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

/// 28.4 の点へベクトルを足す。
///
/// # 契約
/// - 後: 成分ごとの和。あふれは飽和する
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn((i64, i64), (i64, i64)) -> (i64, i64))]
const fn fixed_add(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (p.0.saturating_add(u.0), p.1.saturating_add(u.1))
}

/// 28.4 の点からベクトルを引く。
///
/// # 契約
/// - 後: 成分ごとの差。あふれは飽和する
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn((i64, i64), (i64, i64)) -> (i64, i64))]
const fn fixed_sub(p: (i64, i64), u: (i64, i64)) -> (i64, i64) {
    (p.0.saturating_sub(u.0), p.1.saturating_sub(u.1))
}

/// 全象限の 3 つの点 (2 つの制御点と終点) を整数規則で求める。
///
/// # 契約
/// - 前: `w` と `h` はこの象限の楕円の半分のベクトル
/// - 後: 反時計回りの象限 `quadrant` の 3 点
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&ArcBox, (i64, i64), (i64, i64), Quadrant) -> [(i64, i64); 3])]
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
///
/// # 契約
/// - 前: `chain` の最後はこの象限の始点
/// - 後: 反時計回りの象限 `quadrant` の 3 点を足した列
/// - 変える: chain
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Vec<(i64, i64)>, &ArcBox, Quadrant))]
fn append_full_quadrant(chain: &mut Vec<(i64, i64)>, arcbox: &ArcBox, quadrant: Quadrant) {
    chain.extend(full_quadrant_points(arcbox, arcbox.w, arcbox.h, quadrant));
}

/// 3 次ベジェ 1 区間を平坦化して `chain` へ足す。HFD の返す列は始点を含まない。
///
/// # 契約
/// - 前: `chain` の最後はベジェの始点
/// - 拒む: 32 ビットの平坦化器の届かない大きさなら `End`
/// - 後: 始点の次から終点までを足した列
/// - 変える: chain
/// - 失敗: 変えうる chain — 始点の次の途中まで足した分が残る
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &mut Vec<(i64, i64)>, [(i64, i64); 4]) -> Result<(), End>)]
fn append_flat_bezier(api: &'static str, chain: &mut Vec<(i64, i64)>, controls: [(i64, i64); 4]) -> Result<(), End> {
    chain.extend(bezier_flatten_hfd(api, controls)?);
    Ok(())
}

/// RoundRect の輪郭を 28.4 固定小数点で平坦化する。角は win32k の直径から半径への単精度の換算と最も近い固定小数点への丸めを使う。
///
/// # 契約
/// - 前: `area` は装置の画素の左・上・右・下。`corner` は API の楕円の直径
/// - 拒む: 32 ビットの平坦化器の届かない大きさなら `End`
/// - 後: 右辺の上の角の終わりから反時計回りに回る開いた折れ線 (閉路の重ねた最後の点は含まない)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, Extent, [i64; 4], (i32, i32)) -> Result<Vec<(i64, i64)>, End>)]
pub(super) fn roundrect_geometry(api: &'static str, extent: Extent, [l, t, r, b]: [i64; 4], corner: (i32, i32)) -> Result<Vec<(i64, i64)>, End> {
    let arcbox = ArcBox::new(extent, l, t, r, b);
    let (il, it, ir, ib) = (wrap_i32(l), wrap_i32(t), wrap_i32(r), wrap_i32(b));
    let half_w = ef_half_diff(ir, il);
    let half_h = ef_half_diff(ib, it);
    let scale = |value: i32, half: f32| {
        if half == 0.0 {
            0.0
        } else {
            let magnitude = value.checked_neg().unwrap_or(i32::MAX).unsigned_abs();
            let ratio = f32_from_i32_exact(i32::try_from(magnitude).unwrap_or(i32::MAX)) / half;
            if ratio > 2.0 { 1.0 } else { ratio * 0.5 }
        }
    };
    let sx = scale(corner.0, half_w);
    let sy = scale(corner.1, half_h);
    let small = |v: i64| f32_from_i32_exact(i32::try_from(v).unwrap_or(i32::MAX));
    let rounded = |v: f32| round_fixed(v);
    let w = (rounded(small(arcbox.w.0) * sx), rounded(small(arcbox.w.1) * sx));
    let h = (rounded(small(arcbox.h.0) * sy), rounded(small(arcbox.h.1) * sy));
    let mut chain = vec![fixed_sub(arcbox.a, h)];
    let push_bezier = |chain: &mut Vec<(i64, i64)>, c1: (i64, i64), c2: (i64, i64), end: (i64, i64)| -> Result<(), End> {
        let start = chain.last().copied().ok_or(state("丸い矩形の角"))?;
        append_flat_bezier(api, chain, [start, c1, c2, end])
    };
    let q = full_quadrant_points(&arcbox, w, h, Quadrant::First);
    push_bezier(&mut chain, q[0], q[1], q[2])?;
    chain.push(fixed_add(arcbox.b, w));
    let q = full_quadrant_points(&arcbox, w, h, Quadrant::Second);
    push_bezier(&mut chain, q[0], q[1], q[2])?;
    chain.push(fixed_add(arcbox.c, h));
    let q = full_quadrant_points(&arcbox, w, h, Quadrant::Third);
    push_bezier(&mut chain, q[0], q[1], q[2])?;
    chain.push(fixed_sub(arcbox.d, w));
    let q = full_quadrant_points(&arcbox, w, h, Quadrant::Fourth);
    push_bezier(&mut chain, q[0], q[1], q[2])?;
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
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, i64, i64, i64, i64, (i64, i64), (i64, i64)) -> Result<ArcGeometry, End>)]
pub(super) fn arc_geometry(api: &'static str, l: i64, t: i64, r: i64, b: i64, start: (i64, i64), end: (i64, i64)) -> Result<ArcGeometry, End> {
    let arcbox = ArcBox::new(Extent::Framed, l, t, r, b);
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
        // 270 度から東へ跨ぐ partial 象限は 360 度で終わる。
        let boundary_angle = if qnext == Quadrant::First && a0 != 0.0 { 360.0 } else { qnext.start_angle() };
        append_partial(&mut controls, &arcbox, v0, a0, qnext.axis(), boundary_angle);
        let mut quadrant = qnext;
        while quadrant != q1 {
            append_full_quadrant(&mut controls, &arcbox, quadrant);
            quadrant = quadrant.next();
        }
        append_partial(&mut controls, &arcbox, q1.axis(), q1.start_angle(), v1, a1);
    }
    let flattened = flatten_polybezier(api, &controls)?;
    Ok(ArcGeometry { controls, flattened, center: arcbox.center })
}

#[cfg(kani)]
mod proofs;
