//! 単精度の語を、幅の狭い形の値にする。
//!
//! 実機 (guest/d3d11clears.golden・guest/d3d11half.golden) の規則は docs/measured/d3d11.md。計算は語の整数の演算だけでするので、
//! どのホストでも同じ値になる。

/// 32 ビットの浮動小数点の語の 1.0。
pub const ONE: u32 = 0x3F80_0000;
/// 無限大の語。
pub const INFINITY: u32 = 0x7F80_0000;
/// 符号のビット。
pub const SIGN: u32 = 0x8000_0000;
/// 半精度の無限大の語 (5 ビットの指数が全て 1)。
const HALF_INFINITY: u32 = 0x1F << 10;

/// 0 以上の値の語を仮数と 2 の冪 (値は 仮数 / 2^冪) に分ける。
///
/// # 契約
/// - 前: `bits` は 0 以上の有限の値 @caller
/// - 後: 正規の値は隠れた 1 を足した 24 ビットの仮数 @kani(shading_unorm_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (桁を分けるだけ)
#[must_use]
pub const fn parts(bits: u32) -> (u64, u32) {
    let [b0, b1, b2, _] = bits.to_le_bytes();
    let fraction = u64::from_le_bytes([b0, b1, b2 & 0x7F, 0, 0, 0, 0, 0]);
    let power = (bits >> 23) & 0xFF;
    if power == 0 { (fraction, 149) } else { (fraction | 0x80_0000, 150u32.wrapping_sub(power)) }
}

/// 二つの整数の真ん中の値の丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// 偶数へ。
    Even,
    /// 大きい方へ。
    Up,
}

/// `value` の下の `drop` ビットを落とし、最も近い整数にする。真ん中の値は `tie` の向きへ丸める。
///
/// # 契約
/// - 前: `drop` は 64 未満 @caller
/// - 後: 2^`drop` で割った値に最も近い整数 @kani(shading_unorm_is_nearest)
///
/// 篩型で絞らない: 値はどの値でも (桁を落とすだけ)
#[must_use]
pub const fn rounded(value: u64, drop: u32, tie: Tie) -> u64 {
    let (whole, low) = (value >> drop, value & (1u64 << drop).wrapping_sub(1));
    let half = (1u64 << drop) >> 1;
    let up = low > half || (low == half && half != 0 && (matches!(tie, Tie::Up) || whole & 1 == 1));
    if up { whole.wrapping_add(1) } else { whole }
}

/// 0 から 1 の値の語を 0 から `most` の整数にする。実機の描画器は単精度で掛けてから整数へ丸める。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、1 以上は `most`、他は `most` 倍を単精度に丸めた値の最も近い整数。真ん中の値は `tie` の向き @test(sake::guests d3d11clears::the_default_host_matches_windows) @kani(shading_unorm_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn unorm(bits: u32, most: u32, tie: Tie) -> u32 {
    if bits & SIGN != 0 || bits > INFINITY {
        return 0;
    }
    if bits >= ONE {
        return most;
    }
    // 1 より小さい値の冪は 24 以上で、積の 24 桁より下は 24 桁まで。
    let (fraction, power) = parts(bits);
    if power >= 63 {
        return 0;
    }
    let product = fraction.wrapping_mul(sake_mem::guest::long(most));
    let extra = 40u32.saturating_sub(product.leading_zeros());
    let [n0, n1, n2, n3, ..] = rounded(rounded(product, extra, Tie::Even), power.wrapping_sub(extra), tie).to_le_bytes();
    u32::from_le_bytes([n0, n1, n2, n3])
}

/// 値の語を半精度の語にする。
///
/// # 契約
/// - 後: 0 の方へ切り捨てた値。大きすぎる値は最大の有限の値、無限大はそのまま、数でない値は仮数の上の桁を残した静かな値 @test(half_targets_keep_the_masked_parts) @test(sake::guests d3d11clears::the_default_host_matches_windows) @kani(shading_half_truncates)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn half(bits: u32) -> u32 {
    let sign = (bits & SIGN) >> 16;
    let size = bits & !SIGN;
    if size > INFINITY {
        return sign | HALF_INFINITY | 0x200 | ((size >> 13) & 0x3FF);
    }
    if size == INFINITY {
        return sign | HALF_INFINITY;
    }
    /// 65536.0 の語 (半精度の有限の値より大きい最小の 2 の冪)。
    const LARGE: u32 = 0x4780_0000;
    /// 2^-14 の語 (半精度の最小の正規の値)。
    const NORMAL: u32 = 0x3880_0000;
    if size >= LARGE {
        return sign | (HALF_INFINITY - 1);
    }
    if size >= NORMAL {
        return sign | (size.wrapping_sub(0x3800_0000) >> 13);
    }
    let shift = 126u32.wrapping_sub(size >> 23);
    let fraction = (size & 0x7F_FFFF) | 0x80_0000;
    if shift < 32 { sign | (fraction >> shift) } else { sign }
}

/// シェーダーの出した値の語を、描く先の半精度の語にする。実機の描画器は、消すときと違い、数でない値の仮数を残さない。
///
/// # 契約
/// - 後: 数でない値は符号を保って指数と仮数の全ての桁が 1、他は [`half`] @test(half_targets_keep_the_masked_parts) @test(sake::guests d3d11half::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn drawn_half(bits: u32) -> u32 {
    if bits & !SIGN > INFINITY { (bits & SIGN) >> 16 | 0x7FFF } else { half(bits) }
}
