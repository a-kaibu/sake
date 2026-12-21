//! 座標の対応付けの純粋な数学 — 丸め・整数の浮動小数点化・行列の積・写像のパイプライン。
//! 実機の写像は単精度の逐次 (xfprobe 群で確定): 入力は int_f32 に丸まり、伸幅の比は f32 の積、
//! 丸めは最後に一度だけ半は上へ。

use sake_cpu::integer::{low_u32, saturating_i64_from_i128};

use super::{DcState, Xform};

/// 最近接に丸める割り算 (半は零から遠ざかる — MulDiv と同じ)。`den` が 0 なら `None`。
///
/// # 契約
/// - 拒む: `den` が 0 なら `None`
/// - 後: `num / den` を最近接に丸めた値 (半は零から遠ざかる)
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(i64, i64) -> Option<i64>)]
#[must_use]
pub(super) fn round_div(num: i64, den: i64) -> Option<i64> {
    if den == 0 {
        return None;
    }
    let negative = (num < 0) != (den < 0);
    let mag = num.unsigned_abs();
    let denmag = den.unsigned_abs();
    let q = mag.saturating_add(denmag / 2).checked_div(denmag).unwrap_or(0);
    let max = i64::MAX.cast_unsigned();
    let q = q.min(max).cast_signed();
    Some(if negative { q.wrapping_neg() } else { q })
}

/// 浮動小数点を半は上への最近接の整数にする (floor(v + 0.5) — kikizake xform worldorg-0:
/// 12.5 は 13 で -6.5 は -6)。`as` を使わずにビットの分解で求める — 桁落ちする分は床への
/// 切り捨て (負でも床は二の補数のシフトと同じ)。値が i64 に入らなければ飽和する。
///
/// # 契約
/// - 拒む: 失敗しない (NaN・無限なら 0)
/// - 後: floor(v + 0.5)
///
/// 篩型で絞らない: 整数はどの値でも (ビットを分解するだけ)
#[flux_rs::spec(fn(f64) -> i64)]
#[must_use]
pub(crate) fn round_half_up(v: f64) -> i64 {
    let shifted = v + 0.5;
    if !shifted.is_finite() {
        return 0;
    }
    let bits = shifted.to_bits();
    let sign = bits >> 63;
    let exp = ((bits >> 52) & 0x7ff).cast_signed();
    let frac = bits & 0x000f_ffff_ffff_ffff;
    if exp == 0 {
        // 非正規か 0 — 絶対値は 1 より小さい。床は 0 か -1。
        return if sign == 0 || shifted == 0.0 { 0 } else { -1 };
    }
    // 値 = 毛髪x2^(exp-1075)、毛髪 = 2^52 + frac (正規)。
    let mantissa = i128::from((1u64 << 52) | frac);
    let power = exp.wrapping_sub(1075);
    // 大きすぎれば飽和 (2^63 なら符号の桁まで毛髪が届く)。
    if power >= 11 {
        return if sign == 0 { i64::MAX } else { i64::MIN };
    }
    let magnitude = if power >= 0 {
        mantissa.wrapping_shl(low_u32(power.cast_unsigned()))
    } else {
        // 右へ落とす — 二の補数の負への床は、毛髪の絶対値を落としてから負にすると天井になる。
        // 床が要るので、負なら落ちる分があれば 1 多く引く。
        let drop = low_u32(power.unsigned_abs());
        if drop >= 64 {
            return if sign == 0 { 0 } else { -1 };
        }
        let dropped = mantissa & (1i128.wrapping_shl(drop).wrapping_sub(1));
        let mut mag = mantissa.wrapping_shr(drop);
        if sign != 0 && dropped != 0 {
            mag = mag.wrapping_add(1);
        }
        mag
    };
    let signed = if sign == 0 { magnitude } else { magnitude.wrapping_neg() };
    saturating_i64_from_i128(signed)
}

/// i32 を最も近い f32 に丸める (最近接・同距離なら偶数 — ハードウェアの整数→浮動小数点の
/// 変換と同じ)。2^24 までは厳密で、それを超えると下位の桁が落ちる: 543452197 は 543452224 に
/// 丸まる (xfprobe4/5 で実測 — LPtoDP の入力はこの変換を経てから縮尺に掛かる)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: v に最も近い f32 (同距離なら偶数の桁)
///
/// 篩型で絞らない: 整数はどの値でも (ビットを分解するだけ)
#[flux_rs::spec(fn(i32) -> f32)]
#[must_use]
pub(crate) fn int_f32(v: i32) -> f32 {
    let mag = v.unsigned_abs();
    if mag == 0 {
        return 0.0;
    }
    let top = 31u32.wrapping_sub(mag.leading_zeros());
    let mut exp = 127u32.wrapping_add(top);
    let significand = if top <= 23 {
        mag.wrapping_shl(23u32.wrapping_sub(top))
    } else {
        let shift = top.wrapping_sub(23);
        let half = 1u32.wrapping_shl(shift.wrapping_sub(1));
        let mut kept = mag.wrapping_shr(shift);
        let dropped = mag & 1u32.wrapping_shl(shift).wrapping_sub(1);
        if dropped > half || (dropped == half && kept & 1 == 1) {
            kept = kept.wrapping_add(1);
            if kept == 1 << 24 {
                kept >>= 1;
                exp = exp.wrapping_add(1);
            }
        }
        kept
    };
    let bits = (u32::from(v < 0) << 31) | (exp << 23) | (significand & 0x007f_ffff);
    f32::from_bits(bits)
}

/// 論理の座標に世界の変換を掛ける (行ベクトル x 行列)。丸めずに返す — 丸めは写像の最後に一度だけ。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 変換の結果 (単精度 — 実機の写像は単精度の逐次、xfprobe4-7 で確定)
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&Xform, i32, i32) -> (f32, f32))]
#[must_use]
pub(crate) fn world_transform(m: &Xform, x: i32, y: i32) -> (f32, f32) {
    // 単精度の逐次 — xfprobe6/7 で実測: 3301030 x 7/11 は厳密なら 2100655 だが実機は 2100656
    // (f32 で前計算した比の積が f32 に丸まる形)。入力は int_f32 の変換を経る。
    let (xf, yf) = (int_f32(x), int_f32(y));
    let [m11, m12, m21, m22, dx, dy] = matrix_fields(m);
    (xf * m11 + yf * m21 + dx, xf * m12 + yf * m22 + dy)
}

/// 行列の 6 成分を単精度に展開する (m11・m12・m21・m22・dx・dy の順)。
///
/// # 契約
/// - 後: 成分の浮動小数点の並び
///
/// 篩型で絞らない: 整数はどの値でも (ビットを並べるだけ)
#[flux_rs::spec(fn(&Xform) -> [f32; 6])]
#[must_use]
const fn matrix_fields(m: &Xform) -> [f32; 6] {
    [f32::from_bits(m.m11), f32::from_bits(m.m12), f32::from_bits(m.m21), f32::from_bits(m.m22), f32::from_bits(m.dx), f32::from_bits(m.dy)]
}

/// 行列の積 (2x3 のアフィン): 左の行列に右の行列を続けた変換。
///
/// # 契約
/// - 後: 積の行列 (行ベクトルの規約 [x y 1] M — 左の変換の後に右の変換。
///   kikizake xform combinexform-0 — c.m11 = a.m11 b.m11 + a.m12 b.m21)
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&Xform, &Xform) -> Xform)]
#[must_use]
pub(super) fn multiply_xform(l: &Xform, r: &Xform) -> Xform {
    let a = matrix_fields(l);
    let b = matrix_fields(r);
    let product = [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ];
    Xform { m11: product[0].to_bits(), m12: product[1].to_bits(), m21: product[2].to_bits(), m22: product[3].to_bits(), dx: product[4].to_bits(), dy: product[5].to_bits() }
}

/// 装置の座標を論理の座標に写す (逆写像):
/// 論理 = round((装置 - ビューポートの原点) x ウィンドウの伸幅 / ビューポートの伸幅) + ウィンドウの原点。
/// GM_ADVANCED では更に世界の変換の逆行列を掛ける。
///
/// # 契約
/// - 後: 逆写像の座標 (飽和)
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&DcState, i32, i32) -> (i64, i64))]
#[must_use]
pub(crate) fn dp_to_logical(state: &DcState, x: i32, y: i32) -> (i64, i64) {
    // 逆変換も途中で丸めず最後に一度だけ丸める (順変換と同じ — kikizake xform worldorg-0)。
    let m = &state.mapping;
    let identity = m.world.is_identity();
    if identity && m.viewport_ext == m.window_ext {
        return (
            i64::from(x).saturating_sub(i64::from(state.viewport.0)).saturating_add(i64::from(state.window.0)),
            i64::from(y).saturating_sub(i64::from(state.viewport.1)).saturating_add(i64::from(state.window.1)),
        );
    }
    let axis = |value: i32, viewport: i32, viewport_ext: i32, window_ext: i32, window: i32| -> f32 {
        // 逆変換も単精度の逐次 (xfprobe8/9 で実測: 1334556 x 11/7 は厳密なら 2097159 だが
        // 実機は 2097160 — f32 の比の積に丸まる形)。順変換と同じく入力は int_f32 を経る。
        let shifted = int_f32(value) - int_f32(viewport);
        let unscaled = if viewport_ext == 0 {
            0.0
        } else {
            shifted * (int_f32(window_ext) / int_f32(viewport_ext))
        };
        unscaled + int_f32(window)
    };
    let (mut lx, mut ly) = (axis(x, state.viewport.0, m.viewport_ext.0, m.window_ext.0, state.window.0), axis(y, state.viewport.1, m.viewport_ext.1, m.window_ext.1, state.window.1));
    if !identity {
        let [m11, m12, m21, m22, dx, dy] = matrix_fields(&m.world);
        let det = m11 * m22 - m12 * m21;
        if det != 0.0 {
            let (xf, yf) = (lx - dx, ly - dy);
            let rx = (xf * m22 - yf * m21) / det;
            let ry = (yf * m11 - xf * m12) / det;
            lx = rx;
            ly = ry;
        }
    }
    (round_half_up(f64::from(lx)), round_half_up(f64::from(ly)))
}
