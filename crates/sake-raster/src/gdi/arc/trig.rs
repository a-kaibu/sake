//! 固定小数点の正弦と余弦と逆正接。

use super::*;

/// win32kbase の gaefSin。1 象限を 32 等分した正弦の表。
pub(super) const GAEF_SIN: [u32; 33] = [
    0x0000_0000, 0x3d48_fb30, 0x3dc8_bd36, 0x3e16_4083, 0x3e47_c5c2, 0x3e78_cfcc, 0x3e94_a031, 0x3eac_7cd4,
    0x3ec3_ef15, 0x3eda_e880, 0x3ef1_5aea, 0x3f03_9c3d, 0x3f0e_39da, 0x3f18_7fc0, 0x3f22_6799, 0x3f2b_eb4a,
    0x3f35_04f3, 0x3f3d_aef9, 0x3f45_e403, 0x3f4d_9f02, 0x3f54_db31, 0x3f5b_941a, 0x3f61_c598, 0x3f67_6bd8,
    0x3f6c_835e, 0x3f71_0908, 0x3f74_fa0b, 0x3f78_53f8, 0x3f7b_14be, 0x3f7d_3aac, 0x3f7e_c46d, 0x3f7f_b10f,
    0x3f80_0000,
];

/// win32kbase の gaefArctan。atan(i/32) を度数で持つ表。33 番目は後ろの 0。
pub(super) const GAEF_ARCTAN: [u32; 34] = [
    0x0000_0000, 0x3fe5_1bca, 0x4064_e2aa, 0x40ab_62eb, 0x40e4_0022, 0x410e_172e, 0x4129_ea1c, 0x4145_6ce7,
    0x4160_9474, 0x417b_5695, 0x418a_d50b, 0x4197_c365, 0x41a4_72c8, 0x41b0_e026, 0x41bd_08f7, 0x41c8_eb2f,
    0x41d4_853a, 0x41df_d5f7, 0x41ea_dcae, 0x41f5_9908, 0x4200_0583, 0x4205_197c, 0x420a_08ba, 0x420e_d3a7,
    0x4213_7ac6, 0x4217_feb4, 0x421c_601d, 0x4220_9fbe, 0x4224_be63, 0x4228_bcdf, 0x422c_9c0c, 0x4230_5ccb,
    0x4234_0000, 0x0000_0000,
];

/// 32/90 (32 等分の表へ角度を写す因子)。
pub(super) const FP_SINE_FACTOR: f32 = f32::from_bits(0x3eb6_0b61);

/// 4/3。
pub(super) const FP_4DIV3: f32 = f32::from_bits(0x3faa_aaab);

/// win32kbase の FP_PI (標準の pi より 1 ulp 低い)。
pub(super) const FP_PI: f32 = f32::from_bits(0x4049_0fda);

/// 小さい角度差で表の余弦・正弦を捨てる境界。
pub(super) const FP_3_0: f32 = 3.0;

/// 2^-16。端点がほぼ同じ方向かを決めるしきい値。
pub(super) const FP_EPSILON: f32 = f32::from_bits(0x3780_0000);

/// 反時計回りの象限 (`First` は 0 度から 90 度)。表を番号で引かず、象限ごとの値を match で決める
/// (番号が 0 から 3 の外になる値を型で持てない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Quadrant {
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
    pub(super) const fn next(self) -> Quadrant {
        match self {
            Quadrant::First => Quadrant::Second,
            Quadrant::Second => Quadrant::Third,
            Quadrant::Third => Quadrant::Fourth,
            Quadrant::Fourth => Quadrant::First,
        }
    }

    /// 反時計回りに `to` まで進む象限の数。
    pub(super) fn until(self, to: Quadrant) -> i32 {
        let mut quadrant = self;
        let mut count = 0;
        while quadrant != to {
            quadrant = quadrant.next();
            count = i32::saturating_add(count, 1);
        }
        count
    }

    /// 象限の始まりの角度 (度)。
    pub(super) const fn start_angle(self) -> f32 {
        match self {
            Quadrant::First => 0.0,
            Quadrant::Second => 90.0,
            Quadrant::Third => 180.0,
            Quadrant::Fourth => 270.0,
        }
    }

    /// 象限の始まりの単位ベクトル `(cos,sin)`。
    pub(super) const fn axis(self) -> (f32, f32) {
        match self {
            Quadrant::First => (1.0, 0.0),
            Quadrant::Second => (0.0, 1.0),
            Quadrant::Third => (-1.0, 0.0),
            Quadrant::Fourth => (0.0, -1.0),
        }
    }

    /// vArctan の八分位 (下位 2 ビットが基の向き、4 が対角を越えた印) の象限。
    pub(super) const fn of_octant(octant: u32) -> Quadrant {
        match octant & 3 {
            0 => Quadrant::First,
            1 => Quadrant::Second,
            2 => Quadrant::Fourth,
            _ => Quadrant::Third,
        }
    }
}

/// `value` の負の符号を見る。IEEE の -0 は win32k の comiss と同じく負に数えない。
pub(super) fn negative(value: f32) -> bool {
    value.is_sign_negative() && value != 0.0
}

/// `value` から切り捨てた整数を引いた小数部。引き算は単精度。
pub(super) fn fraction(value: f32) -> f32 {
    value - f32_from_i32_exact(trunc_i32(value))
}

/// win32kbase の efSin。角度を 32 等分の正弦表で線形に補間する。
pub(super) fn ef_sin(degrees: f32) -> f32 {
    let neg = negative(degrees);
    let magnitude = if neg { -degrees } else { degrees };
    let scaled = magnitude * FP_SINE_FACTOR;
    let index_float = trunc_i32(scaled);
    let frac = fraction(scaled);
    let quadrant = index_float >> 5;
    let index = sake_num::host_len((index_float & 31).unsigned_abs());
    let mut sign = i32::from(neg);
    let positive_sign = i32::from(!neg);
    if quadrant & 2 != 0 {
        sign = positive_sign;
    }
    let value = if quadrant & 1 != 0 {
        let hi = f32::from_bits(GAEF_SIN.get(32usize.saturating_sub(index)).copied().absent(Absent::PastEnd, 0));
        let lo = f32::from_bits(GAEF_SIN.get(31usize.saturating_sub(index)).copied().absent(Absent::PastEnd, 0));
        hi - (hi - lo) * frac
    } else {
        let lo = f32::from_bits(GAEF_SIN.get(index).copied().absent(Absent::PastEnd, 0));
        let hi = f32::from_bits(GAEF_SIN.get(index.saturating_add(1)).copied().absent(Absent::PastEnd, 0));
        lo + (hi - lo) * frac
    };
    if sign != 0 { -value } else { value }
}

/// win32kbase の efCos。efSin(degrees + 90) そのもの。
pub(super) fn ef_cos(degrees: f32) -> f32 {
    ef_sin(degrees + 90.0)
}

/// win32kfull の vCosSin が並べる `(cos, sin)`。
pub(super) fn cos_sin(degrees: f32) -> (f32, f32) {
    (ef_cos(degrees), ef_sin(degrees))
}

/// 3 度未満の弧で使う Taylor 級数の余弦・正弦。win32kfull 0x14032d618 の逐次単精度の規則。
pub(super) fn cos_sin_precise(degrees: f32) -> (f32, f32) {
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
