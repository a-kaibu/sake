//! 塗りつぶす色と深さ (32 ビットの浮動小数点の語) を、形の画素にする。
//!
//! 実機 (guest/d3d11clears.golden) の規則は docs/measured/d3d11.md。計算は語の整数の演算だけでするので、どのホストでも同じ値になる。

use super::{Coding, Field, fields};

/// 32 ビットの浮動小数点の語の 1.0。
const ONE: u32 = 0x3F80_0000;
/// 無限大の語。
const INFINITY: u32 = 0x7F80_0000;
/// 符号のビット。
pub const SIGN: u32 = 0x8000_0000;
/// 半精度の無限大の語 (5 ビットの指数が全て 1)。
const HALF_INFINITY: u32 = 0x1F << 10;

/// sRGB の値 1 から 255 の、その値になる最小の 12 ビットの線形の値 (実機の描画器は 0 から 4095 に丸めてから表を引く。
/// 規則は docs/measured/d3d11.md)。
static SRGB: [u32; 255] = [
    1, 2, 4, 5, 6, 7, 9, 10, 11, 12, 14, 15, 16, 18, 19, 21, 23, 24, 26, 28,
    30, 32, 34, 37, 39, 42, 44, 47, 49, 52, 55, 58, 61, 64, 68, 71, 74, 78, 82, 85,
    89, 93, 97, 102, 106, 110, 115, 119, 124, 129, 134, 139, 144, 149, 154, 160, 165, 171, 177, 183,
    189, 195, 201, 207, 214, 220, 227, 234, 241, 248, 255, 262, 270, 277, 285, 293, 300, 308, 317, 325,
    333, 342, 350, 359, 368, 377, 386, 395, 405, 414, 424, 434, 444, 454, 464, 474, 485, 495, 506, 517,
    528, 539, 550, 562, 573, 585, 597, 609, 621, 633, 645, 658, 670, 683, 696, 709, 722, 736, 749, 763,
    777, 790, 805, 819, 833, 848, 862, 877, 892, 907, 922, 938, 953, 969, 985, 1001, 1017, 1033, 1049, 1066,
    1083, 1100, 1117, 1134, 1151, 1169, 1186, 1204, 1222, 1240, 1259, 1277, 1296, 1314, 1333, 1352, 1372, 1391, 1410, 1430,
    1450, 1470, 1490, 1510, 1531, 1552, 1572, 1593, 1615, 1636, 1657, 1679, 1701, 1723, 1745, 1767, 1790, 1812, 1835, 1858,
    1881, 1904, 1928, 1951, 1975, 1999, 2023, 2048, 2072, 2097, 2122, 2146, 2172, 2197, 2222, 2248, 2274, 2300, 2326, 2352,
    2379, 2406, 2433, 2460, 2487, 2514, 2542, 2570, 2597, 2626, 2654, 2682, 2711, 2740, 2769, 2798, 2827, 2857, 2886, 2916,
    2946, 2977, 3007, 3038, 3068, 3099, 3130, 3162, 3193, 3225, 3257, 3289, 3321, 3354, 3386, 3419, 3452, 3485, 3518, 3552,
    3586, 3620, 3654, 3688, 3722, 3757, 3792, 3827, 3862, 3897, 3933, 3969, 4005, 4041, 4077,
];

/// 0 以上の値の語を仮数と 2 の冪 (値は 仮数 / 2^冪) に分ける。
///
/// # 契約
/// - 前: `bits` は 0 以上の有限の値 @caller
/// - 後: 正規の値は隠れた 1 を足した 24 ビットの仮数 @kani(d3d11_unorm_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (桁を分けるだけ)
const fn parts(bits: u32) -> (u64, u32) {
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
/// - 後: 2^`drop` で割った値に最も近い整数 @kani(d3d11_unorm_is_nearest)
///
/// 篩型で絞らない: 値はどの値でも (桁を落とすだけ)
const fn rounded(value: u64, drop: u32, tie: Tie) -> u64 {
    let (whole, low) = (value >> drop, value & (1u64 << drop).wrapping_sub(1));
    let half = (1u64 << drop) >> 1;
    let up = low > half || (low == half && half != 0 && (matches!(tie, Tie::Up) || whole & 1 == 1));
    if up { whole.wrapping_add(1) } else { whole }
}

/// 0 から 1 の値の語を 0 から `most` の整数にする。実機の描画器は単精度で掛けてから整数へ丸める。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、1 以上は `most`、他は `most` 倍を単精度に丸めた値の最も近い整数。真ん中の値は `tie` の向き @test(sake::guests d3d11clears::the_default_host_matches_windows) @kani(d3d11_unorm_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub(crate) const fn unorm(bits: u32, most: u32, tie: Tie) -> u32 {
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

/// -1 から 1 の値の語を `width` ビットの符号つきの値にする。
///
/// # 契約
/// - 後: 数でない値は 0、他は [`unorm`] の丸め方で、正の最大の値を掛けた値 (2 の補数) @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
const fn snorm(bits: u32, width: u32) -> u32 {
    let size = unorm(bits & !SIGN, ones(width) >> 1, Tie::Even);
    if bits & SIGN == 0 { size } else { 0u32.wrapping_sub(size) & ones(width) }
}

/// 値の語を、小数を捨てた `width` ビットの整数にする。
///
/// # 契約
/// - 前: `width` は 1 から 32 @caller
/// - 後: 数でない値と負の値は 0、入らない値は最大の値、他は小数を捨てた値 @test(sake::guests d3d11clears::the_default_host_matches_windows) @kani(d3d11_uint_truncates) @kani(d3d11_uint8_truncates)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub(crate) const fn uint(bits: u32, width: u32) -> u32 {
    if bits & SIGN != 0 || bits > INFINITY || bits < ONE {
        return 0;
    }
    let power = (bits >> 23).wrapping_sub(127);
    if power >= width {
        return ones(width);
    }
    let fraction = (bits & 0x7F_FFFF) | 0x80_0000;
    if power <= 23 { fraction >> 23u32.wrapping_sub(power) } else { fraction << power.wrapping_sub(23) }
}

/// 値の語を、小数を捨てた 32 ビットの整数にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、入らない値は最大の値、他は小数を捨てた値 @test(sake::guests d3d11rects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn whole(bits: u32) -> u32 {
    uint(bits, 32)
}

/// 値の語を、小数を捨てた `width` ビットの符号つきの整数にする。
///
/// # 契約
/// - 前: `width` は 1 から 32 @caller
/// - 後: 数でない値は 0、入らない値は近い方の端、他は小数を捨てた値 (2 の補数) @test(sake::guests d3d11clears::the_default_host_matches_windows) @kani(d3d11_sint_truncates)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub(crate) const fn sint(bits: u32, width: u32) -> u32 {
    let (size, most) = (uint(bits & !SIGN, 32), ones(width) >> 1);
    if bits & SIGN == 0 {
        return if size > most { most } else { size };
    }
    let least = most.wrapping_add(1);
    0u32.wrapping_sub(if size > least { least } else { size }) & ones(width)
}

/// 下の `width` ビットが 1 の語。
///
/// # 契約
/// - 後: 32 以上なら全てのビットが 1 @kani(d3d11_raw_keeps_low_bits)
///
/// 篩型で絞らない: 幅はどの値でも
#[must_use]
pub const fn ones(width: u32) -> u32 {
    if width >= 32 { u32::MAX } else { (1u32 << width).wrapping_sub(1) }
}

/// 値の語を sRGB の 8 ビットの値にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、1 以上は 255、他は 0 から 4095 の整数に丸めてから表を引いた値。真ん中の値は `tie` の向き @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (表を引くだけ)
#[must_use]
pub fn srgb(bits: u32, tie: Tie) -> u32 {
    let linear = unorm(bits, 4095, tie);
    SRGB.iter().map(|least| u32::from(*least <= linear)).sum()
}

/// 値の語を半精度の語にする。
///
/// # 契約
/// - 後: 0 の方へ切り捨てた値。大きすぎる値は最大の有限の値、無限大はそのまま、数でない値の仮数は、元の仮数を 13 ビット・3 ビット・0 ビットずらした下の 10 ビットの和 (論理和) @test(sake::guests d3d11clears::the_default_host_matches_windows) @test(sake::guests d3d11resolve::the_default_host_matches_windows) @kani(d3d11_half_truncates)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn half(bits: u32) -> u32 {
    let sign = (bits & SIGN) >> 16;
    let size = bits & !SIGN;
    if size > INFINITY {
        return sign | HALF_INFINITY | (((size >> 13) | (size >> 3) | size) & 0x3FF);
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

/// 値の語を、5 ビットの指数と残りの仮数の、符号の無い `width` ビットの値にする。
///
/// # 契約
/// - 前: `width` は 6 から 15 @caller
/// - 後: 数でない値は全てのビットが 1、負の値は 0、他は [`half`] の仮数の上の桁 @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub(crate) const fn small(bits: u32, width: u32) -> u32 {
    if bits & !SIGN > INFINITY {
        ones(width)
    } else if bits & SIGN != 0 {
        0
    } else {
        half(bits) >> 15u32.wrapping_sub(width)
    }
}

/// 赤・緑・青の語を、9 ビットの仮数三つと共通の 5 ビットの指数の語 (R9G9B9E5_SHAREDEXP) にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、65408 を超える値は 65408。一番大きい値の仮数が 9 ビットに収まる最小の指数で、仮数は最も近い整数 (真ん中なら大きい方) @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
fn shared(rgb: [u32; 3]) -> u32 {
    /// 65408.0 の語。
    const MOST: u32 = 0x477F_8000;
    let kept = rgb.map(|bits| if bits & SIGN != 0 || bits > INFINITY { 0 } else { bits.min(MOST) });
    let [r, g, b] = kept;
    let most = r.max(g).max(b);
    let mantissa = |bits: u32, power: u32| {
        let (fraction, scale) = parts(bits);
        let drop = scale.wrapping_add(power).wrapping_sub(24);
        let [low, high, ..] = if drop < 63 { rounded(fraction, drop, Tie::Up).to_le_bytes() } else { [0; 8] };
        u32::from_le_bytes([low, high, 0, 0])
    };
    let power = (most >> 23).saturating_sub(111);
    let power = if mantissa(most, power) == 512 { power.wrapping_add(1) } else { power };
    mantissa(r, power) | (mantissa(g, power) << 9) | (mantissa(b, power) << 18) | (power << 27)
}

/// 32 ビットの浮動小数点の形の語。
///
/// # 契約
/// - 後: 正規でない値は符号だけの 0、他はそのまま @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
const fn single(bits: u32) -> u32 {
    if bits & INFINITY == 0 { bits & SIGN } else { bits }
}

/// 幅 `width` ビットずつ、下から詰めた画素のバイト列。
pub(super) fn packed(fields: &[(u32, u32)], bytes: usize) -> Vec<u8> {
    let (mut word, mut at) = (0u128, 0u32);
    for (value, width) in fields {
        word |= u128::from(*value).unbounded_shl(at);
        at = at.saturating_add(*width);
    }
    word.to_le_bytes().into_iter().take(bytes).collect()
}

/// DXGI_FORMAT_R9G9B9E5_SHAREDEXP。
pub(super) const SHARED: u32 = 0x43;

/// 色 `color` (赤・緑・青・アルファの語) の、形 `format` の一画素。
///
/// # 契約
/// - 拒む: 色の画素の形でなければ `None`
/// - 後: 画素のバイト列 @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub fn color(format: u32, color: [u32; 4]) -> Option<Vec<u8>> {
    let [r, g, b, _] = color;
    if format == SHARED {
        return Some(shared([r, g, b]).to_le_bytes().to_vec());
    }
    let code = |field: &Field| {
        let bits = field.channel.of(color);
        match field.coding {
            Coding::Single => single(bits),
            Coding::Half => half(bits),
            Coding::Small => small(bits, field.width),
            Coding::Unorm => unorm(bits, ones(field.width), Tie::Even),
            Coding::Srgb => srgb(bits, Tie::Up),
            Coding::Snorm => snorm(bits, field.width),
            Coding::Uint => uint(bits, field.width),
            Coding::Sint => sint(bits, field.width),
            Coding::Unused => 0,
        }
    };
    let fields = fields(format)?;
    let codes: Vec<(u32, u32)> = fields.iter().map(|field| (code(field), field.width)).collect();
    Some(packed(&codes, super::bytes(fields)))
}

/// 整数 `values` (赤・緑・青・アルファの語) の下の桁を、そのまま欄に置いた、形 `format` の一画素。
///
/// # 契約
/// - 拒む: 色の画素の形でなければ `None`
/// - 後: 画素のバイト列。R9G9B9E5_SHAREDEXP は 0 @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (桁を切るだけ)
#[must_use]
pub fn raw(format: u32, values: [u32; 4]) -> Option<Vec<u8>> {
    if format == SHARED {
        return Some(vec![0; 4]);
    }
    let fields = fields(format)?;
    let codes: Vec<(u32, u32)> = fields.iter().map(|field| (field.channel.of(values) & ones(field.width), field.width)).collect();
    Some(packed(&codes, super::bytes(fields)))
}

/// ClearView の値の語を、ステンシルの 8 ビットの値にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、255 以上は 255、他は最も近い整数 (真ん中なら偶数) @test(sake::guests d3d11rects::the_default_host_matches_windows) @kani(d3d11_stencil_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn stencil(bits: u32) -> u32 {
    /// 255.0 の語。
    const MOST: u32 = 0x437F_0000;
    if bits & SIGN != 0 || bits > INFINITY {
        return 0;
    }
    if bits >= MOST {
        return 255;
    }
    let (fraction, power) = parts(bits);
    if power >= 63 {
        return 0;
    }
    let [low, ..] = rounded(fraction, power, Tie::Even).to_le_bytes();
    u32::from_le_bytes([low, 0, 0, 0])
}

/// 塗りつぶせる深さの値か。
///
/// # 契約
/// - 後: 0 から 1 (負の 0 を含む) なら真 @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn depth_range(bits: u32) -> bool {
    bits <= ONE || bits == SIGN
}

/// 深さとステンシルの面を塗る値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cleared {
    /// 塗る方 (1 は深さ、2 はステンシル)。
    pub flags: u32,
    /// 深さの値の語。
    pub depth: u32,
    /// ステンシルの値。
    pub stencil: u32,
}

/// 塗る値 `Cleared` の、形 `format` の一画素と、書くビットの覆い。
///
/// # 契約
/// - 拒む: 深さの形でなければ `None`
/// - 後: 画素のバイト列と、書くビットが 1 の覆い @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub fn depth(format: u32, Cleared { flags, depth: value, stencil }: Cleared) -> Option<(Vec<u8>, Vec<u8>)> {
    let stencil = stencil & 0xFF;
    let (near, far) = (if flags & 1 == 0 { 0 } else { u32::MAX }, if flags & 2 == 0 { 0 } else { u32::MAX });
    let pair = |a: u32, b: u32| a.to_le_bytes().into_iter().chain(b.to_le_bytes()).collect::<Vec<u8>>();
    Some(match format {
        0x14 => (pair(single(value), stencil), pair(near, far)),
        0x28 => (single(value).to_le_bytes().to_vec(), near.to_le_bytes().to_vec()),
        0x2D => (packed(&[(unorm(value, 0xFF_FFFF, Tie::Even), 24), (stencil, 8)], 4), packed(&[(near & 0xFF_FFFF, 24), (far & 0xFF, 8)], 4)),
        0x37 => (packed(&[(unorm(value, 0xFFFF, Tie::Even), 16)], 2), packed(&[(near, 16)], 2)),
        _ => return None,
    })
}
