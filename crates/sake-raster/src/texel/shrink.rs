//! 画素の平均。標本の多い面をまとめた画素と、縮小した段の画素: 前の段の隣り合う 2 つずつの画素の平均。
//!
//! 平均の丸めは形ごとに違い、実機 (guest/d3d11mips.golden) の規則は docs/measured/d3d11.md。

use sake_num::{Absent, OrAbsent as _, host_len};

use crate::single::low_f32;

use super::encode::{SHARED, Tie, half, ones, packed, small, srgb, unorm};
use super::{Coding, Field, bytes, fields};

/// SSE の計算が、数の組から生む数でない値の語。
const INDEFINITE: u32 = 0xFFC0_0000;

/// sRGB の 8 ビットの値ごとの、実機の線形の値の語。
static LINEAR: [u32; 256] = [
    0x0000_0000, 0x399F_22B4, 0x3A1F_22B4, 0x3A6E_B40F, 0x3A9F_22B4, 0x3AC6_EB61, 0x3AEE_B40F, 0x3B0B_3E5E,
    0x3B1F_22B4, 0x3B33_070B, 0x3B46_EB61, 0x3B5B_518D, 0x3B70_F18D, 0x3B83_E1C6, 0x3B8F_E616, 0x3B9C_87FD,
    0x3BA9_C9B7, 0x3BB7_AD6F, 0x3BC6_3549, 0x3BD5_6361, 0x3BE5_39C1, 0x3BF5_BA70, 0x3C03_73B5, 0x3C0C_6152,
    0x3C15_A706, 0x3C1F_45BE, 0x3C29_3E6B, 0x3C33_91F7, 0x3C3E_414B, 0x3C49_4D46, 0x3C54_B6CA, 0x3C60_7EB4,
    0x3C6C_A5DF, 0x3C79_2D22, 0x3C83_0AA8, 0x3C89_AFA0, 0x3C90_85DD, 0x3C97_8DC7, 0x3C9E_C7C2, 0x3CA6_3433,
    0x3CAD_D37D, 0x3CB5_A601, 0x3CBD_AC22, 0x3CC5_E63B, 0x3CCE_54AD, 0x3CD6_F7D5, 0x3CDF_D010, 0x3CE8_DDB9,
    0x3CF2_212E, 0x3CFB_9AC6, 0x3D02_A56C, 0x3D07_98DF, 0x3D0C_A7E7, 0x3D11_D2B0, 0x3D17_1965, 0x3D1C_7C31,
    0x3D21_FB3C, 0x3D27_96B2, 0x3D2D_4EBB, 0x3D33_2380, 0x3D39_152E, 0x3D3F_23E6, 0x3D45_4FD4, 0x3D4B_991F,
    0x3D51_FFEF, 0x3D58_846A, 0x3D5F_26B7, 0x3D65_E6FE, 0x3D6C_C564, 0x3D73_C20F, 0x3D7A_DD25, 0x3D81_0B66,
    0x3D84_B793, 0x3D88_7330, 0x3D8C_3E4A, 0x3D90_18F6, 0x3D94_0345, 0x3D97_FD4A, 0x3D9C_0716, 0x3DA0_20BB,
    0x3DA4_4A4B, 0x3DA8_83D7, 0x3DAC_CD70, 0x3DB1_2728, 0x3DB5_9110, 0x3DBA_0B38, 0x3DBE_95B3, 0x3DC3_3092,
    0x3DC7_DBE2, 0x3DCC_97B6, 0x3DD1_641F, 0x3DD6_412C, 0x3DDB_2EEF, 0x3DE0_2D77, 0x3DE5_3CD4, 0x3DEA_5D19,
    0x3DEF_8E56, 0x3DF4_D093, 0x3DFA_23E8, 0x3DFF_8861, 0x3E02_7F07, 0x3E05_4280, 0x3E08_0EA5, 0x3E0A_E379,
    0x3E0D_C107, 0x3E10_A755, 0x3E13_966C, 0x3E16_8E53, 0x3E19_8F11, 0x3E1C_98AE, 0x3E1F_AB32, 0x3E22_C6A3,
    0x3E25_EB09, 0x3E29_186C, 0x3E2C_4ED2, 0x3E2F_8E45, 0x3E32_D6C8, 0x3E36_2865, 0x3E39_8322, 0x3E3C_E706,
    0x3E40_5419, 0x3E43_CA62, 0x3E47_49E8, 0x3E4A_D2B1, 0x3E4E_64C6, 0x3E52_002B, 0x3E55_A4E9, 0x3E59_5307,
    0x3E5D_0A8B, 0x3E60_CB7C, 0x3E64_95E0, 0x3E68_69BF, 0x3E6C_4720, 0x3E70_2E08, 0x3E74_1E7F, 0x3E78_188C,
    0x3E7C_1C38, 0x3E80_14C2, 0x3E82_203C, 0x3E84_308D, 0x3E86_45BA, 0x3E88_5FC5, 0x3E8A_7EB2, 0x3E8C_A283,
    0x3E8E_CB3D, 0x3E90_F8E1, 0x3E93_2B74, 0x3E95_62F8, 0x3E97_9F71, 0x3E99_E0E2, 0x3E9C_274E, 0x3E9E_72B7,
    0x3EA0_C322, 0x3EA3_1892, 0x3EA5_7308, 0x3EA7_D289, 0x3EAA_3718, 0x3EAC_A0B7, 0x3EAF_0F69, 0x3EB1_8333,
    0x3EB3_FC16, 0x3EB6_7A15, 0x3EB8_FD34, 0x3EBB_8576, 0x3EBE_12E1, 0x3EC0_A571, 0x3EC3_3D2D, 0x3EC5_DA17,
    0x3EC8_7C33, 0x3ECB_2383, 0x3ECD_D00B, 0x3ED0_81CD, 0x3ED3_38CC, 0x3ED5_F50B, 0x3ED8_B68D, 0x3EDB_7D54,
    0x3EDE_4965, 0x3EE1_1AC1, 0x3EE3_F16B, 0x3EE6_CD67, 0x3EE9_AEB6, 0x3EEC_955D, 0x3EEF_815D, 0x3EF2_72BA,
    0x3EF5_6976, 0x3EF8_6594, 0x3EFB_6717, 0x3EFE_6E02, 0x3F00_BD2B, 0x3F02_460C, 0x3F03_D1A5, 0x3F05_5FF9,
    0x3F06_F106, 0x3F08_84D1, 0x3F0A_1B57, 0x3F0B_B49D, 0x3F0D_50A2, 0x3F0E_EF69, 0x3F10_90F2, 0x3F12_3540,
    0x3F13_DC53, 0x3F15_862D, 0x3F17_32CF, 0x3F18_E23B, 0x3F1A_9471, 0x3F1C_4973, 0x3F1E_0143, 0x3F1F_BBE1,
    0x3F21_7950, 0x3F23_398F, 0x3F24_FCA2, 0x3F26_C288, 0x3F28_8B43, 0x3F2A_56D5, 0x3F2C_253F, 0x3F2D_F681,
    0x3F2F_CA9E, 0x3F31_A197, 0x3F33_7B6C, 0x3F35_5820, 0x3F37_37B5, 0x3F39_1A28, 0x3F3A_FF7E, 0x3F3C_E7B7,
    0x3F3E_D2D4, 0x3F40_C0D6, 0x3F42_B1C0, 0x3F44_A592, 0x3F46_9C4D, 0x3F48_95F3, 0x3F4A_9284, 0x3F4C_9203,
    0x3F4E_9470, 0x3F50_99CD, 0x3F52_A21A, 0x3F54_AD59, 0x3F56_BB8C, 0x3F58_CCB3, 0x3F5A_E0CF, 0x3F5C_F7E2,
    0x3F5F_11EE, 0x3F61_2EF2, 0x3F63_4EF1, 0x3F65_71EC, 0x3F67_97E3, 0x3F69_C0D8, 0x3F6B_ECCD, 0x3F6E_1BC2,
    0x3F70_4DBA, 0x3F72_82B4, 0x3F74_BAB1, 0x3F76_F5B3, 0x3F79_33BB, 0x3F7B_74CB, 0x3F7D_B8E3, 0x3F80_0000,
];

/// 一つの段の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    /// 行の歩幅 (バイト)。
    pub row: u32,
    /// 奥行きの歩幅 (バイト)。
    pub slice: u32,
    /// 幅・高さ・奥行き (画素)。
    pub size: [u32; 3],
}

impl Grid {
    /// 一画素が `size` バイトの並びの、位置 (`x`, `y`, `z`) の画素の範囲。
    ///
    /// # 契約
    /// - 拒む: 番地があふれれば `None`
    /// - 後: `size` バイトの範囲 @test(sake::guests d3d11mips::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (あふれは拒む)
    fn place(self, [x, y, z]: [u32; 3], size: usize) -> Option<core::ops::Range<usize>> {
        let row = z.checked_mul(self.slice)?.checked_add(y.checked_mul(self.row)?)?;
        let start = host_len(row).checked_add(host_len(x).checked_mul(size)?)?;
        Some(start..start.checked_add(size)?)
    }
}

/// 0 から 1 の整数の平均の丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mean {
    /// 和を割り、真ん中なら `Tie` の向き。
    Exact(Tie),
    /// 単精度の値にしてから足して割り、単精度のまま整数へ戻す。
    Float,
}

/// 形 `format` の、0 から 1 の整数の平均の丸め方。
///
/// # 契約
/// - 後: 10:10:10:2 と四色の 8 ビットの形は偶数へ、sRGB の形と 16 ビットに詰めた形は単精度、他は大きい方へ @test(sake::guests d3d11mips::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
const fn mean(format: u32) -> Mean {
    match format {
        0x18 | 0x1C | 0x57 | 0x58 => Mean::Exact(Tie::Even),
        0x1D | 0x55 | 0x56 | 0x5B | 0x5D | 0x73 => Mean::Float,
        _ => Mean::Exact(Tie::Up),
    }
}

/// 5 ビットの指数と `width` ビットの仮数の値 `bits` の、単精度の値。
///
/// # 契約
/// - 前: `width` は 5 から 10 で、`bits` は `width` + 5 ビット @caller
/// - 後: 同じ値。数でない値は 0x7FFFFFFF @test(halves_widen_and_narrow_back)
///
/// 篩型で絞らない: ビットはどの値でも (全てに単精度の値がある)
pub(super) fn widened(bits: u32, width: u32) -> f32 {
    let (power, fraction) = (bits >> width, bits & ones(width));
    match power {
        0 => low_f32(fraction) * f32::from_bits(113u32.wrapping_sub(width) << 23),
        31 => f32::from_bits(if fraction == 0 { 0x7F80_0000 } else { 0x7FFF_FFFF }),
        _ => f32::from_bits((power.wrapping_add(112) << 23) | (fraction << 23u32.wrapping_sub(width))),
    }
}

/// SSE の単精度の和。数でない値の語も、どのホストでも同じになる。
///
/// # 契約
/// - 後: 近い偶数へ丸めた和。数でない値があれば先の方、無限大どうしの差は 0xFFC00000 @test(sums_keep_the_first_nan)
///
/// 篩型で絞らない: 値はどの値でも (IEEE の規則で計算する)
pub(super) fn sum(left: f32, right: f32) -> f32 {
    if left.is_nan() {
        return left;
    }
    if right.is_nan() {
        return right;
    }
    let found = left + right;
    if found.is_nan() { f32::from_bits(INDEFINITE) } else { found }
}

/// 値 `values` を先頭から順に単精度で足し、数で割った値の語。
///
/// # 契約
/// - 前: 数は 4 か 8 @caller
/// - 後: 足すごとに丸めた和の平均。先に出た数でない値が残る @test(sake::guests d3d11mips::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (IEEE の規則で計算する)
fn average(values: impl ExactSizeIterator<Item = f32>) -> u32 {
    let share = if values.len() > 4 { 0.125 } else { 0.25 };
    let total = values.reduce(sum).map(|total| if total.is_nan() { total } else { total * share }).absent(Absent::Empty, 0.0);
    total.to_bits()
}

/// `width` ビットの符号つきの値 `texels` の平均。
///
/// # 契約
/// - 前: 数は 4 か 8、`width` は 8 か 16 @caller
/// - 後: 和を割り、小さい方へ丸めた 2 の補数 @test(sake::guests d3d11mips::the_default_host_matches_windows) @kani(d3d11_signed_means)
///
/// 篩型で絞らない: 値はどの値でも (桁を切って足す)
pub(super) fn signed(texels: &[u32], width: u32) -> u32 {
    let up = 32u32.saturating_sub(width);
    let mut sum = 0i32;
    for texel in texels {
        sum = sum.wrapping_add((texel << up).cast_signed() >> up);
    }
    (sum >> texels.len().trailing_zeros()).cast_unsigned() & ones(width)
}

/// 0 から `most` の整数 `texels` の平均。
///
/// # 契約
/// - 前: 数は 4 か 8、値は 16 ビット @caller
/// - 後: 最も近い整数。真ん中なら `tie` の向き @test(sake::guests d3d11mips::the_default_host_matches_windows) @kani(d3d11_unsigned_means)
///
/// 篩型で絞らない: 値はどの値でも (足して割るだけ)
pub(super) fn unsigned(texels: &[u32], tie: Tie) -> u32 {
    let mut sum = 0u32;
    for texel in texels {
        sum = sum.wrapping_add(*texel);
    }
    let drop = texels.len().trailing_zeros();
    let middle = (1u32 << drop) >> 1;
    let up = sum.wrapping_add(middle) >> drop;
    if tie == Tie::Even && sum & ones(drop) == middle { up & !1 } else { up }
}

/// 形 `format` の欄 `field` の値 `texels` の平均。
///
/// # 契約
/// - 拒む: 整数の欄は `None`
/// - 後: 欄の書き方の値の平均。32 ビットの浮動小数点の数でない値は 0 と数える @test(sake::guests d3d11mips::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (欄の書き方で読む)
fn blended(format: u32, field: Field, texels: &[u32]) -> Option<u32> {
    let each = texels.iter().copied();
    Some(match field.coding {
        Coding::Single => average(each.map(f32::from_bits).map(|value| if value.is_nan() { 0.0 } else { value })),
        Coding::Half => half(average(each.map(|bits| {
            let size = widened(bits & 0x7FFF, 10);
            f32::from_bits(size.to_bits() | ((bits & 0x8000) << 16))
        }))),
        Coding::Small => small(average(each.map(|bits| widened(bits, field.width.wrapping_sub(5)))), field.width),
        Coding::Srgb => {
            let values = each.map(|bits| LINEAR.get(host_len(bits)).copied().map(f32::from_bits)).collect::<Option<Vec<f32>>>()?;
            srgb(average(values.into_iter()), Tie::Even)
        }
        Coding::Snorm => signed(texels, field.width),
        Coding::Unorm | Coding::Unused => match mean(format) {
            Mean::Exact(tie) => unsigned(texels, tie),
            Mean::Float => {
                let most = ones(field.width);
                let step = 1.0 / low_f32(most);
                unorm(average(each.map(|value| low_f32(value) * step)), most, Tie::Even)
            }
        },
        Coding::Uint | Coding::Sint => return None,
    })
}

/// 画素 `words` の、欄ごとの平均の画素。
///
/// # 契約
/// - 拒む: 平均の無い欄があれば `None`
/// - 後: 欄ごとの平均を並べたバイト列 @test(sake::guests d3d11mips::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素はどの値でも (欄の書き方で読む)
fn blend(format: u32, fields: &[Field], words: &[u128]) -> Option<Vec<u8>> {
    let (mut codes, mut at) = (Vec::new(), 0u32);
    for field in fields {
        let cut = |word: &u128| {
            let [a, b, c, d, ..] = word.checked_shr(at)?.to_le_bytes();
            Some(u32::from_le_bytes([a, b, c, d]) & ones(field.width))
        };
        let texels = words.iter().map(cut).collect::<Option<Vec<u32>>>()?;
        codes.push((blended(format, *field, &texels)?, field.width));
        at = at.checked_add(field.width)?;
    }
    Some(packed(&codes, bytes(fields)))
}

/// 標本をまとめる元の、画素ごとの標本の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 標本が一つ。
    Single,
    /// 画素ごとに四つの同じ標本。
    Quad,
}

/// 形 `format` の並び `from` の中身 `texels` を、一つの標本の並び `to` へまとめる。
///
/// # 契約
/// - 拒む: 画素の形が無いか、四つの標本の平均の無い形か、中身の外なら `None`
/// - 後: `from` の外の画素は、端の画素の写し。行の余りは 0。標本が一つなら画素のバイトをそのまま写し、四つなら四つの同じ値の平均で、浮動小数点の和は無限大へあふれる @test(sake::guests d3d11resolve::the_default_host_matches_windows) @test(even_samples_settle_to_themselves) @test(single_samples_are_copied)
///
/// 篩型で絞らない: 並びはどの値でも (中身の外は拒む)
#[must_use]
pub fn settled(format: u32, source: Source, texels: &[u8], (from, to): (Grid, Grid)) -> Option<Vec<u8>> {
    let fields = fields(format);
    let size = fields.map(|fields| Some(bytes(fields))).absent_with(Absent::Omitted, || (format == SHARED).then_some(4))?;
    let ([across, down, _], [wide, high, _]) = (from.size, to.size);
    let mut made = vec![0; host_len(to.slice)];
    for y in 0..high {
        for x in 0..wide {
            let at = [x.min(across.saturating_sub(1)), y.min(down.saturating_sub(1)), 0];
            let mut word = [0; 16];
            word.get_mut(..size)?.copy_from_slice(texels.get(from.place(at, size)?)?);
            // 共通の指数の形は描けないので、標本の多い面の中身は 0 のまま。
            let mean = match (source, fields) {
                (Source::Quad, Some(fields)) => blend(format, fields, &[u128::from_le_bytes(word); 4])?,
                (Source::Single, _) | (Source::Quad, None) => word.get(..size)?.to_vec(),
            };
            made.get_mut(to.place([x, y, 0], size)?)?.copy_from_slice(&mean);
        }
    }
    Some(made)
}

/// 形 `format` の並び `from` の中身 `texels` を縮めた、次の段の並び `to` の中身。`volume` は、奥行きも縮めるか。
///
/// # 契約
/// - 前: `to` は `from` の次の段 @caller
/// - 拒む: 平均の無い形か、中身の外なら `None`
/// - 後: 画素は、辺ごとに 2 つずつ (長さ 1 の辺は同じ画素を 2 度) の平均。行の余りは 0 @test(sake::guests d3d11mips::the_default_host_matches_windows) @test(flat_images_stay_flat)
///
/// 篩型で絞らない: 並びはどの値でも (中身の外は拒む)
#[must_use]
pub fn halved(format: u32, texels: &[u8], (from, to): (Grid, Grid), volume: bool) -> Option<Vec<u8>> {
    let fields = fields(format)?;
    let size = bytes(fields);
    let pair = |at: u32, edge: u32| [0, 1].map(|next| at.saturating_mul(2).saturating_add(next).min(edge.saturating_sub(1)));
    let texel = |at: [u32; 3]| {
        let mut word = [0; 16];
        word.get_mut(..size)?.copy_from_slice(texels.get(from.place(at, size)?)?);
        Some(u128::from_le_bytes(word))
    };
    let ([across, down, through], [wide, high, deep]) = (from.size, to.size);
    let mut made = vec![0; host_len(to.slice).checked_mul(host_len(deep))?];
    for z in 0..deep {
        for y in 0..high {
            for x in 0..wide {
                let mut words = Vec::new();
                for front in pair(z, through).into_iter().take(if volume { 2 } else { 1 }) {
                    for top in pair(y, down) {
                        for left in pair(x, across) {
                            words.push(texel([left, top, front])?);
                        }
                    }
                }
                made.get_mut(to.place([x, y, z], size)?)?.copy_from_slice(&blend(format, fields, &words)?);
            }
        }
    }
    Some(made)
}
