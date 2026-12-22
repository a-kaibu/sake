//! 塗りつぶす色と深さ (32 ビットの浮動小数点の語) を、形の画素にする。
//!
//! 実機 (guest/d3d11use.golden): 0 から 1 の整数の形は最も近い値に丸め、範囲の外は端に、数でない値は 0 にする。半精度は 0 の方へ
//! 切り捨て、整数の形は小数を捨てる。計算は語の整数の演算だけでするので、どのホストでも同じ値になる。

/// 32 ビットの浮動小数点の語の 1.0。
const ONE: u32 = 0x3F80_0000;
/// 無限大の語。
const INFINITY: u32 = 0x7F80_0000;
/// 符号のビット。
const SIGN: u32 = 0x8000_0000;
/// 半精度の無限大の語 (5 ビットの指数が全て 1)。
const HALF_INFINITY: u32 = 0x1F << 10;

/// sRGB の値 1 から 255 の、その値になる最小の線形の値の語 (IEC 61966-2-1 の曲線を 255 倍して最も近い整数に丸める)。
static SRGB: [u32; 255] = [
    0x391F_22B4, 0x39EE_B40E, 0x3A46_EB61, 0x3A8B_3E5E, 0x3AB3_070B, 0x3ADA_CFB8, 0x3B01_4C33, 0x3B15_3089,
    0x3B29_14DF, 0x3B3C_F936, 0x3B50_F2D1, 0x3B65_FB9B, 0x3B7C_3403, 0x3B89_D060, 0x3B96_2333, 0x3BA3_14BD,
    0x3BB0_A731, 0x3BBE_DCB7, 0x3BCD_B76D, 0x3BDD_3967, 0x3BED_64AF, 0x3BFE_3B46, 0x3C07_DF91, 0x3C10_F91B,
    0x3C1A_6B32, 0x3C24_36C8, 0x3C2E_5CC7, 0x3C38_DE1A, 0x3C43_BBA4, 0x3C4E_F648, 0x3C5A_8EE4, 0x3C66_8654,
    0x3C72_DD71, 0x3C7F_950F, 0x3C86_5702, 0x3C8D_148F, 0x3C94_0396, 0x3C9B_247C, 0x3CA2_77A6, 0x3CA9_FD78,
    0x3CB1_B653, 0x3CB9_A298, 0x3CC1_C2A9, 0x3CCA_16E3, 0x3CD2_9FA4, 0x3CDB_5D4B, 0x3CE4_5032, 0x3CED_78B5,
    0x3CF6_D72E, 0x3D00_35FC, 0x3D05_1BB4, 0x3D0A_1CEC, 0x3D0F_39D0, 0x3D14_728A, 0x3D19_C745, 0x3D1F_382C,
    0x3D24_C567, 0x3D2A_6F22, 0x3D30_3584, 0x3D36_18B7, 0x3D3C_18E4, 0x3D42_3632, 0x3D48_70CA, 0x3D4E_C8D2,
    0x3D55_3E73, 0x3D5B_D1D3, 0x3D62_8318, 0x3D69_526A, 0x3D70_3FEE, 0x3D77_4BCA, 0x3D7E_7624, 0x3D82_DF90,
    0x3D86_9372, 0x3D8A_56CB, 0x3D8E_29AB, 0x3D92_0C27, 0x3D95_FE4F, 0x3D9A_0035, 0x3D9E_11EC, 0x3DA2_3384,
    0x3DA6_6510, 0x3DAA_A6A0, 0x3DAE_F847, 0x3DB3_5A15, 0x3DB7_CC1B, 0x3DBC_4E6B, 0x3DC0_E114, 0x3DC5_8429,
    0x3DCA_37B9, 0x3DCE_FBD6, 0x3DD3_D08F, 0x3DD8_B5F5, 0x3DDD_AC19, 0x3DE2_B30A, 0x3DE7_CAD9, 0x3DEC_F395,
    0x3DF2_2D50, 0x3DF7_7817, 0x3DFC_D3FC, 0x3E01_2087, 0x3E03_DFAE, 0x3E06_A77B, 0x3E09_77F6, 0x3E0C_5126,
    0x3E0F_3314, 0x3E12_1DC5, 0x3E15_1143, 0x3E18_0D95, 0x3E1B_12C2, 0x3E1E_20D1, 0x3E21_37CB, 0x3E24_57B6,
    0x3E27_8099, 0x3E2A_B27D, 0x3E2D_ED68, 0x3E31_3161, 0x3E34_7E70, 0x3E37_D49C, 0x3E3B_33EC, 0x3E3E_9C67,
    0x3E42_0E15, 0x3E45_88FB, 0x3E49_0D22, 0x3E4C_9A90, 0x3E50_314C, 0x3E53_D15D, 0x3E57_7ACA, 0x3E5B_2D9A,
    0x3E5E_E9D4, 0x3E62_AF7E, 0x3E66_7E9F, 0x3E6A_573E, 0x3E6E_3962, 0x3E72_2511, 0x3E76_1A52, 0x3E7A_192C,
    0x3E7E_21A5, 0x3E81_19E2, 0x3E83_27C7, 0x3E85_3A86, 0x3E87_5222, 0x3E89_6E9D, 0x3E8B_8FFC, 0x3E8D_B641,
    0x3E8F_E170, 0x3E92_118B, 0x3E94_4696, 0x3E96_8095, 0x3E98_BF89, 0x3E9B_0377, 0x3E9D_4C62, 0x3E9F_9A4C,
    0x3EA1_ED38, 0x3EA4_452B, 0x3EA6_A226, 0x3EA9_042E, 0x3EAB_6B44, 0x3EAD_D76D, 0x3EB0_48AA, 0x3EB2_BF00,
    0x3EB5_3A71, 0x3EB7_BB00, 0x3EBA_40B1, 0x3EBC_CB85, 0x3EBF_5B81, 0x3EC1_F0A7, 0x3EC4_8AF9, 0x3EC7_2A7C,
    0x3EC9_CF32, 0x3ECC_791E, 0x3ECF_2842, 0x3ED1_DCA2, 0x3ED4_9641, 0x3ED7_5521, 0x3EDA_1946, 0x3EDC_E2B2,
    0x3EDF_B168, 0x3EE2_856A, 0x3EE5_5EBD, 0x3EE8_3D63, 0x3EEB_215D, 0x3EEE_0AB1, 0x3EF0_F95F, 0x3EF3_ED6B,
    0x3EF6_E6D8, 0x3EF9_E5A8, 0x3EFC_E9DE, 0x3EFF_F37E, 0x3F01_8145, 0x3F03_0B82, 0x3F04_9877, 0x3F06_2827,
    0x3F07_BA92, 0x3F09_4FB9, 0x3F0A_E79F, 0x3F0C_8244, 0x3F0E_1FAA, 0x3F0F_BFD2, 0x3F11_62BE, 0x3F13_086E,
    0x3F14_B0E4, 0x3F16_5C22, 0x3F18_0A29, 0x3F19_BAFA, 0x3F1B_6E96, 0x3F1D_24FF, 0x3F1E_DE36, 0x3F20_9A3C,
    0x3F22_5913, 0x3F24_1ABC, 0x3F25_DF38, 0x3F27_A689, 0x3F29_70AF, 0x3F2B_3DAD, 0x3F2D_0D83, 0x3F2E_E032,
    0x3F30_B5BD, 0x3F32_8E24, 0x3F34_6968, 0x3F36_478B, 0x3F38_288F, 0x3F3A_0C73, 0x3F3B_F33A, 0x3F3D_DCE5,
    0x3F3F_C975, 0x3F41_B8EB, 0x3F43_AB48, 0x3F45_A08F, 0x3F47_98BF, 0x3F49_93DB, 0x3F4B_91E3, 0x3F4D_92D8,
    0x3F4F_96BD, 0x3F51_9D92, 0x3F53_A758, 0x3F55_B411, 0x3F57_C3BE, 0x3F59_D65F, 0x3F5B_EBF7, 0x3F5E_0486,
    0x3F60_200E, 0x3F62_3E90, 0x3F64_600C, 0x3F66_8485, 0x3F68_ABFB, 0x3F6A_D670, 0x3F6D_03E5, 0x3F6F_345A,
    0x3F71_67D2, 0x3F73_9E4D, 0x3F75_D7CC, 0x3F78_1451, 0x3F7A_53DD, 0x3F7C_9671, 0x3F7E_DC0E,
];

/// 0 以上の値の語を仮数と 2 の冪 (値は 仮数 / 2^冪) に分ける。
///
/// # 契約
/// - 前: `bits` は 0 以上の有限の値 @caller
/// - 後: 正規の値は隠れた 1 を足した 24 ビットの仮数 @kani(d3d11_unorm_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (桁を分けるだけ)
#[flux_rs::spec(fn(u32) -> (u64, u32))]
const fn parts(bits: u32) -> (u64, u32) {
    let [b0, b1, b2, _] = bits.to_le_bytes();
    let fraction = u64::from_le_bytes([b0, b1, b2 & 0x7F, 0, 0, 0, 0, 0]);
    let power = (bits >> 23) & 0xFF;
    if power == 0 { (fraction, 149) } else { (fraction | 0x80_0000, 150u32.wrapping_sub(power)) }
}

/// `value` の下の `drop` ビットを落とし、最も近い整数 (真ん中なら偶数) にする。
///
/// # 契約
/// - 前: `drop` は 64 未満 @caller
/// - 後: 2^`drop` で割った値に最も近い整数、真ん中なら偶数 @kani(d3d11_unorm_is_nearest)
///
/// 篩型で絞らない: 値はどの値でも (桁を落とすだけ)
#[flux_rs::spec(fn(u64, u32) -> u64)]
const fn even(value: u64, drop: u32) -> u64 {
    let (whole, low) = (value >> drop, value & (1u64 << drop).wrapping_sub(1));
    let half = (1u64 << drop) >> 1;
    let up = low > half || (low == half && half != 0 && whole & 1 == 1);
    if up { whole.wrapping_add(1) } else { whole }
}

/// 0 から 1 の値の語を 0 から `most` の整数にする。実機の描画器は単精度で掛けてから整数へ丸める。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、1 以上は `most`、他は `most` 倍を単精度に丸めた値の最も近い整数 (どちらも真ん中なら偶数) @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_unorm_is_nearest)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(super) const fn unorm(bits: u32, most: u32) -> u32 {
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
    let product = fraction.wrapping_mul(widened(most));
    let extra = 40u32.saturating_sub(product.leading_zeros());
    let [n0, n1, n2, n3, ..] = even(even(product, extra), power.wrapping_sub(extra)).to_le_bytes();
    u32::from_le_bytes([n0, n1, n2, n3])
}

/// 32 ビットの値を 64 ビットにする。
///
/// # 契約
/// - 後: 同じ値
///
/// 篩型で絞らない: 値はどの値でも (桁を足すだけ)
#[flux_rs::spec(fn(u32) -> u64)]
const fn widened(value: u32) -> u64 {
    let [a, b, c, d] = value.to_le_bytes();
    u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0])
}

/// -1 から 1 の値の語を 8 ビットの符号つきの値 (127 倍) にする。
///
/// # 契約
/// - 後: 数でない値は 0、他は [`unorm`] の丸め方で 127 倍した値 (2 の補数) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> u32)]
const fn snorm8(bits: u32) -> u32 {
    let size = unorm(bits & !SIGN, 127);
    if bits & SIGN == 0 { size } else { 0u32.wrapping_sub(size) & 0xFF }
}

/// 値の語を、小数を捨てた 8 ビットの整数にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、255 以上は 255、他は小数を捨てた値 @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_uint8_truncates)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn uint8(bits: u32) -> u32 {
    /// 255.0 の語。
    const MOST: u32 = 0x437F_0000;
    if bits & SIGN != 0 || bits > INFINITY {
        return 0;
    }
    if bits >= MOST {
        return 0xFF;
    }
    let (fraction, power) = parts(bits);
    if power >= 63 {
        return 0;
    }
    let [low, ..] = (fraction >> power).to_le_bytes();
    u32::from_le_bytes([low, 0, 0, 0])
}

/// 値の語を sRGB の 8 ビットの値にする。
///
/// # 契約
/// - 後: 数でない値と負の値は 0、1 以上は 255、他は曲線の値に最も近い整数 @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> u32)]
fn srgb(bits: u32) -> u32 {
    if bits & SIGN != 0 || bits > INFINITY {
        return 0;
    }
    SRGB.iter().map(|least| u32::from(*least <= bits)).sum()
}

/// 値の語を半精度の語にする。
///
/// # 契約
/// - 後: 0 の方へ切り捨てた値。大きすぎる値は最大の有限の値、無限大と数でない値はそのまま @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_half_truncates)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn half(bits: u32) -> u32 {
    let sign = (bits & SIGN) >> 16;
    let size = bits & !SIGN;
    if size > INFINITY {
        return sign | HALF_INFINITY | 0x200;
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

/// 32 ビットの浮動小数点の形の語。
///
/// # 契約
/// - 後: 正規でない値は符号だけの 0、他はそのまま @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> u32)]
const fn single(bits: u32) -> u32 {
    if bits & INFINITY == 0 { bits & SIGN } else { bits }
}

/// 幅 `width` ビットずつ、下から詰めた画素のバイト列。
///
/// # 契約
/// - 後: 欄を下から並べた `bytes` バイト
///
/// 篩型で絞らない: 欄はどの値でも (桁をずらして重ねるだけ)
#[flux_rs::spec(fn(&[(u32, u32)], usize) -> Vec<u8>)]
fn packed(fields: &[(u32, u32)], bytes: usize) -> Vec<u8> {
    let (word, _) = fields.iter().fold((0u32, 0u32), |(word, at), (value, width)| (word | value.checked_shl(at).unwrap_or(0), at.saturating_add(*width)));
    word.to_le_bytes().into_iter().take(bytes).collect()
}

/// 色 `color` (赤・緑・青・アルファの語) の、形 `format` の一画素。
///
/// # 契約
/// - 拒む: 測っていない形は `None`
/// - 後: 画素のバイト列 @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, [u32; _]) -> Option<Vec<u8>>)]
pub(super) fn color(format: u32, color: [u32; 4]) -> Option<Vec<u8>> {
    let [r, g, b, a] = color;
    let bytes = |fields: [u32; 4]| packed(&fields.map(|field| (field, 8)), 4);
    let singles = |fields: &[u32]| fields.iter().flat_map(|field| single(*field).to_le_bytes()).collect();
    Some(match format {
        0x02 => singles(&color),
        0x10 => singles(&[r, g]),
        0x29 => singles(&[r]),
        0x0A => color.iter().flat_map(|field| half(*field).to_le_bytes().into_iter().take(2)).collect(),
        0x22 => packed(&[(half(r), 16), (half(g), 16)], 4),
        0x36 => packed(&[(half(r), 16)], 2),
        0x18 => packed(&[(unorm(r, 1023), 10), (unorm(g, 1023), 10), (unorm(b, 1023), 10), (unorm(a, 3), 2)], 4),
        0x1C => bytes(color.map(|field| unorm(field, 255))),
        0x1D => bytes([srgb(r), srgb(g), srgb(b), unorm(a, 255)]),
        0x1E => bytes(color.map(uint8)),
        0x1F => bytes(color.map(snorm8)),
        0x31 => packed(&[(unorm(r, 255), 8), (unorm(g, 255), 8)], 2),
        0x38 => packed(&[(unorm(r, 65535), 16)], 2),
        0x3D => packed(&[(unorm(r, 255), 8)], 1),
        0x41 => packed(&[(unorm(a, 255), 8)], 1),
        0x55 => packed(&[(unorm(b, 31), 5), (unorm(g, 63), 6), (unorm(r, 31), 5)], 2),
        0x57 => bytes([b, g, r, a].map(|field| unorm(field, 255))),
        0x5B => bytes([srgb(b), srgb(g), srgb(r), unorm(a, 255)]),
        _ => return None,
    })
}

/// 塗りつぶせる深さの値か。
///
/// # 契約
/// - 後: 0 から 1 (負の 0 を含む) なら真 @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn depth_range(bits: u32) -> bool {
    bits <= ONE || bits == SIGN
}

/// 深さ `value` とステンシル `stencil` の、形 `format` の一画素と、旗 `flags` (1 は深さ、2 はステンシル) の書くビットの覆い。
///
/// # 契約
/// - 拒む: 深さの形でなければ `None`
/// - 後: 画素のバイト列と、書くビットが 1 の覆い @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Option<(Vec<u8>, Vec<u8>)>)]
pub(super) fn depth(format: u32, flags: u32, value: u32, stencil: u32) -> Option<(Vec<u8>, Vec<u8>)> {
    let stencil = stencil & 0xFF;
    let (near, far) = (if flags & 1 == 0 { 0 } else { u32::MAX }, if flags & 2 == 0 { 0 } else { u32::MAX });
    let pair = |a: u32, b: u32| a.to_le_bytes().into_iter().chain(b.to_le_bytes()).collect::<Vec<u8>>();
    Some(match format {
        0x14 => (pair(single(value), stencil), pair(near, far)),
        0x28 => (single(value).to_le_bytes().to_vec(), near.to_le_bytes().to_vec()),
        0x2D => (packed(&[(unorm(value, 0xFF_FFFF), 24), (stencil, 8)], 4), packed(&[(near & 0xFF_FFFF, 24), (far & 0xFF, 8)], 4)),
        0x37 => (packed(&[(unorm(value, 0xFFFF), 16)], 2), packed(&[(near, 16)], 2)),
        _ => return None,
    })
}
