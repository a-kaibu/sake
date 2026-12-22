//! 画素の色の並びの変換。
//!
//! 16 ビットの色どうしは 16 ビットのまま、他は不透明度を掛けない 8 ビットずつの色 ([`Color`]) を経て変換する。どの式も、色と不透明度の
//! 全ての組か全ての値で Windows と照らした (guest/gdipconv.golden)。

#[cfg(kani)]
mod proofs;

use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::palette::Palette;

/// 不透明度を掛けない色: 青・緑・赤・不透明度。ARGB の番号の小さい端のバイトの並び。
pub(in crate::win::gdiplus) type Color = [u8; 4];

/// 16 ビットの色と不透明度の最大 (1.0)。
const FULL: i16 = 8192;

/// 8 ビットの色の値の、16 ビットの色の値。16 ビットの色は光の強さに比例する (sRGB の曲線を戻した値 × 8192 を近い整数に)。
const WIDE: [u16; 256] = [
    0, 2, 5, 7, 10, 12, 15, 17, 20, 22, 25, 27, 30, 33, 36, 39, 42, 46, 50, 53,
    57, 61, 66, 70, 75, 80, 85, 90, 95, 101, 106, 112, 118, 125, 131, 138, 145, 152, 159, 166,
    174, 182, 190, 198, 206, 215, 224, 233, 242, 252, 261, 271, 281, 292, 302, 313, 324, 335, 347, 358,
    370, 382, 395, 407, 420, 433, 446, 460, 474, 488, 502, 516, 531, 546, 561, 576, 592, 608, 624, 641,
    657, 674, 691, 709, 726, 744, 762, 781, 799, 818, 838, 857, 877, 897, 917, 937, 958, 979, 1001, 1022,
    1044, 1066, 1088, 1111, 1134, 1157, 1181, 1204, 1228, 1253, 1277, 1302, 1327, 1353, 1378, 1404, 1431, 1457, 1484, 1511,
    1539, 1566, 1594, 1623, 1651, 1680, 1709, 1739, 1768, 1798, 1829, 1859, 1890, 1921, 1953, 1985, 2017, 2049, 2082, 2115,
    2148, 2182, 2216, 2250, 2285, 2320, 2355, 2390, 2426, 2462, 2498, 2535, 2572, 2610, 2647, 2685, 2723, 2762, 2801, 2840,
    2880, 2920, 2960, 3000, 3041, 3082, 3124, 3166, 3208, 3250, 3293, 3336, 3380, 3423, 3467, 3512, 3557, 3602, 3647, 3693,
    3739, 3785, 3832, 3879, 3927, 3974, 4022, 4071, 4120, 4169, 4218, 4268, 4318, 4369, 4419, 4471, 4522, 4574, 4626, 4679,
    4732, 4785, 4838, 4892, 4947, 5001, 5056, 5111, 5167, 5223, 5280, 5336, 5393, 5451, 5509, 5567, 5625, 5684, 5743, 5803,
    5863, 5923, 5984, 6045, 6106, 6168, 6230, 6293, 6356, 6419, 6482, 6546, 6611, 6675, 6740, 6806, 6871, 6938, 7004, 7071,
    7138, 7206, 7274, 7342, 7411, 7480, 7550, 7619, 7690, 7760, 7831, 7903, 7974, 8047, 8119, 8192,
];

/// 8 ビットの色の値になる、16 ビットの色の値の最小 (0 から 8192 に収めた値を、sRGB の曲線 × 255 の近い整数にする)。
const LEAST: [u16; 256] = [
    0, 2, 4, 7, 9, 12, 14, 17, 19, 22, 24, 27, 29, 32, 35, 38, 41, 45, 48, 52,
    56, 60, 64, 68, 73, 78, 83, 88, 93, 98, 104, 110, 116, 122, 128, 135, 142, 149, 156, 163,
    170, 178, 186, 194, 203, 211, 220, 229, 238, 247, 257, 267, 277, 287, 297, 308, 319, 330, 341, 353,
    365, 377, 389, 401, 414, 427, 440, 454, 467, 481, 495, 509, 524, 539, 554, 569, 585, 600, 617, 633,
    649, 666, 683, 700, 718, 736, 754, 772, 791, 809, 828, 848, 867, 887, 907, 928, 948, 969, 990, 1012,
    1034, 1055, 1078, 1100, 1123, 1146, 1169, 1193, 1217, 1241, 1266, 1290, 1315, 1341, 1366, 1392, 1418, 1444, 1471, 1498,
    1525, 1553, 1581, 1609, 1637, 1666, 1695, 1724, 1754, 1784, 1814, 1844, 1875, 1906, 1938, 1969, 2001, 2034, 2066, 2099,
    2132, 2166, 2199, 2233, 2268, 2303, 2338, 2373, 2409, 2444, 2481, 2517, 2554, 2591, 2629, 2667, 2705, 2743, 2782, 2821,
    2860, 2900, 2940, 2981, 3021, 3062, 3104, 3145, 3187, 3229, 3272, 3315, 3358, 3402, 3446, 3490, 3535, 3580, 3625, 3670,
    3716, 3763, 3809, 3856, 3903, 3951, 3999, 4047, 4096, 4145, 4194, 4244, 4294, 4344, 4394, 4445, 4497, 4548, 4600, 4653,
    4706, 4759, 4812, 4866, 4920, 4974, 5029, 5084, 5140, 5196, 5252, 5308, 5365, 5423, 5480, 5538, 5597, 5655, 5714, 5774,
    5833, 5894, 5954, 6015, 6076, 6138, 6200, 6262, 6325, 6388, 6451, 6515, 6579, 6643, 6708, 6773, 6839, 6905, 6971, 7038,
    7105, 7173, 7240, 7309, 7377, 7446, 7515, 7585, 7655, 7725, 7796, 7867, 7939, 8011, 8083, 8156,
];

/// 語の一番下のバイト。
///
/// # 契約
/// - 後: 下の 8 ビット
///
/// 篩型で絞らない: 上のビットを捨てるだけ
#[flux_rs::spec(fn(u32) -> u8)]
const fn low_byte(value: u32) -> u8 {
    let [low, ..] = value.to_le_bytes();
    low
}

/// 画素の値の、`shift` ビット目からのバイト。
///
/// # 契約
/// - 後: `shift` だけ右へ動かした値の下の 8 ビット
///
/// 篩型で絞らない: 上のビットを捨てるだけ
#[flux_rs::spec(fn(u64, u32) -> u8)]
const fn byte_at(value: u64, shift: u32) -> u8 {
    let [low, ..] = value.wrapping_shr(shift).to_le_bytes();
    low
}

/// 画素の値を 16 ビットずつに分けた値 (青・緑・赤・不透明度)。
///
/// # 契約
/// - 後: 下から 16 ビットずつ
///
/// 篩型で絞らない: ビットを分けるだけ
#[flux_rs::spec(fn(u64) -> [u16; 4])]
pub(in crate::win::gdiplus) const fn words(value: u64) -> [u16; 4] {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]), u16::from_le_bytes([e, f]), u16::from_le_bytes([g, h])]
}

/// [`words`] の逆。
///
/// # 契約
/// - 後: 下から 16 ビットずつ並べた値
///
/// 篩型で絞らない: ビットを並べるだけ
#[flux_rs::spec(fn([u16; 4]) -> u64)]
pub(in crate::win::gdiplus) const fn joined([blue, green, red, alpha]: [u16; 4]) -> u64 {
    let ([a, b], [c, d], [e, f], [g, h]) = (blue.to_le_bytes(), green.to_le_bytes(), red.to_le_bytes(), alpha.to_le_bytes());
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

/// 5 ビットの値を、上のビットを繰り返して 8 ビットにする。
///
/// # 契約
/// - 後: 下の 5 ビットの値 v の (v << 3) | (v >> 2) @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 上のビットを捨てるだけ
#[flux_rs::spec(fn(u8) -> u8)]
const fn from_five(value: u8) -> u8 {
    let five = value & 31;
    five << 3 | five >> 2
}

/// 6 ビットの値を、上のビットを繰り返して 8 ビットにする。
///
/// # 契約
/// - 後: 下の 6 ビットの値 v の (v << 2) | (v >> 4) @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 上のビットを捨てるだけ
#[flux_rs::spec(fn(u8) -> u8)]
const fn from_six(value: u8) -> u8 {
    let six = value & 63;
    six << 2 | six >> 4
}

/// 色の値 `value` に不透明度 `alpha` を掛ける。
///
/// # 契約
/// - 後: (value × alpha + 127) / 255 の整数の部分で、`value` と `alpha` のどちらも超えない @kani(gdiplus_premultiplied)
///
/// 篩型で絞らない: 掛けて割るだけ
#[flux_rs::spec(fn(u8, u8) -> u8)]
pub(in crate::win::gdiplus) fn premultiplied(value: u8, alpha: u8) -> u8 {
    low_byte(u32::from(value).wrapping_mul(u32::from(alpha)).wrapping_add(127) / 255)
}

/// 不透明度 `alpha` を掛けた色の値 `value` を、掛ける前の値に戻す。
///
/// # 契約
/// - 後: 不透明度の 16 ビットの逆数を切り捨て、積も切り捨てて 255 で止めた値。不透明度が 0 なら `value` のまま @kani(gdiplus_premultiplied)
///
/// 篩型で絞らない: 掛けて割るだけ
#[flux_rs::spec(fn(u8, u8) -> u8)]
fn unmultiplied(value: u8, alpha: u8) -> u8 {
    match (255u32 << 16).checked_div(u32::from(alpha)) {
        Some(inverse) => low_byte((u32::from(value).wrapping_mul(inverse) >> 16).min(255)),
        None => value,
    }
}

/// 8 ビットの色の値を 16 ビットにする。
///
/// # 契約
/// - 後: [`WIDE`] の値 @kani(gdiplus_wide_channels)
///
/// 篩型で絞らない: 表を引くだけ
#[flux_rs::spec(fn(u8) -> u16)]
pub(in crate::win::gdiplus) fn widened(value: u8) -> u16 {
    WIDE.get(usize::from(value)).map_or(0, |wide| *wide)
}

/// 16 ビットの値を、符号つきとみなして 0 から 8192 に収める。
///
/// # 契約
/// - 後: 0x8000 からの値は 0、8192 より大きければ 8192 @kani(gdiplus_wide_channels)
///
/// 篩型で絞らない: 範囲は Kani が全ての値で確かめる
#[flux_rs::spec(fn(u16) -> u16)]
fn level(word: u16) -> u16 {
    word.cast_signed().clamp(0, FULL).cast_unsigned()
}

/// 16 ビットの色の値を 8 ビットにする。
///
/// # 契約
/// - 後: [`level`] の値以下の [`LEAST`] を持つ最大の値 @kani(gdiplus_wide_channels)
///
/// 篩型で絞らない: 表を引くだけ
#[flux_rs::spec(fn(u16) -> u8)]
pub(in crate::win::gdiplus) fn narrowed(word: u16) -> u8 {
    let level = level(word);
    let mut value = 0u8;
    for bit in [128u8, 64, 32, 16, 8, 4, 2, 1] {
        if LEAST.get(usize::from(value | bit)).is_some_and(|least| *least <= level) {
            value |= bit;
        }
    }
    value
}

/// 8 ビットの不透明度を 16 ビットにする。
///
/// # 契約
/// - 後: alpha × 8192 / 255 の整数の部分で、8192 以下 @kani(gdiplus_wide_channels)
///
/// 篩型で絞らない: 掛けて割るだけ
#[flux_rs::spec(fn(u8) -> u16)]
pub(in crate::win::gdiplus) fn widened_alpha(alpha: u8) -> u16 {
    low_half(u32::from(alpha).wrapping_mul(8192) / 255)
}

/// 16 ビットの不透明度を 8 ビットにする。
///
/// # 契約
/// - 後: [`level`] の値 × 255 / 8192 の整数の部分 @kani(gdiplus_wide_channels)
///
/// 篩型で絞らない: 掛けて割るだけ
#[flux_rs::spec(fn(u16) -> u8)]
pub(in crate::win::gdiplus) fn narrowed_alpha(word: u16) -> u8 {
    low_byte(u32::from(level(word)).wrapping_mul(255) / 8192)
}

/// 語の下の 16 ビット。
///
/// # 契約
/// - 後: 下の 16 ビット
///
/// 篩型で絞らない: 上のビットを捨てるだけ
#[flux_rs::spec(fn(u32) -> u16)]
const fn low_half(value: u32) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 不透明度 `alpha` を掛けた 16 ビットの色の値 `word` を、掛ける前の値に戻す。
///
/// # 契約
/// - 後: 符号つきの不透明度が 1 から 8193 なら、符号つきの word × 8192 / alpha を 0 の方へ切り捨てた下の 16 ビット。0 以下か 8193 を超えれば `word` のまま (8192 を一つだけ超える不透明度は割る) @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 掛けて割るだけ
#[flux_rs::spec(fn(u16, u16) -> u16)]
fn unmultiplied_wide(word: u16, alpha: u16) -> u16 {
    match alpha {
        1..=8193 => {
            let scaled = i32::from(word.cast_signed()).wrapping_mul(i32::from(FULL));
            scaled.checked_div(i32::from(alpha)).map_or(word, |value| low_half(value.cast_unsigned()))
        }
        0 | 8194.. => word,
    }
}

/// 16 ビットの色の値 `word` に不透明度 `alpha` を掛ける。
///
/// # 契約
/// - 後: 符号つきの積を 13 ビット右へ (負の無限大の方向へ) 動かした下の 16 ビット @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 掛けてずらすだけ
#[flux_rs::spec(fn(u16, u16) -> u16)]
fn premultiplied_wide(word: u16, alpha: u16) -> u16 {
    let product = i32::from(word.cast_signed()).wrapping_mul(i32::from(alpha.cast_signed()));
    low_half((product >> 13).cast_unsigned())
}

/// 16 ビットの色の並び `format` の画素を、不透明度を掛けない 16 ビットずつの色にする。
///
/// # 契約
/// - 拒む: 16 ビットの色の並びでなければ `None`
/// - 後: 色の値は 8 ビットを経ずにそのまま。不透明度の無い並びでは 8192 @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどの値でも
#[flux_rs::spec(fn(PixelFormat, u64) -> Option<[u16; 4]>)]
fn wide_color(format: PixelFormat, value: u64) -> Option<[u16; 4]> {
    let [blue, green, red, alpha] = words(value);
    match format {
        PixelFormat::Rgb48 => Some([blue, green, red, FULL.cast_unsigned()]),
        PixelFormat::Argb64 => Some([blue, green, red, alpha]),
        PixelFormat::Pargb64 => Some([unmultiplied_wide(blue, alpha), unmultiplied_wide(green, alpha), unmultiplied_wide(red, alpha), alpha]),
        PixelFormat::Undefined
        | PixelFormat::Index1
        | PixelFormat::Index4
        | PixelFormat::Index8
        | PixelFormat::Gray16
        | PixelFormat::Rgb555
        | PixelFormat::Rgb565
        | PixelFormat::Argb1555
        | PixelFormat::Rgb24
        | PixelFormat::Rgb32
        | PixelFormat::Argb32
        | PixelFormat::Pargb32
        | PixelFormat::Cmyk32 => None,
    }
}

/// 不透明度を掛けない 16 ビットずつの色を、16 ビットの色の並び `format` の画素にする。
///
/// # 契約
/// - 拒む: 16 ビットの色の並びでなければ `None`
/// - 後: [`wide_color`] の逆の向き @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色の値はどの値でも
#[flux_rs::spec(fn(PixelFormat, [u16; 4]) -> Option<u64>)]
fn from_wide_color(format: PixelFormat, [blue, green, red, alpha]: [u16; 4]) -> Option<u64> {
    match format {
        PixelFormat::Rgb48 => Some(joined([blue, green, red, 0])),
        PixelFormat::Argb64 => Some(joined([blue, green, red, alpha])),
        PixelFormat::Pargb64 => Some(joined([premultiplied_wide(blue, alpha), premultiplied_wide(green, alpha), premultiplied_wide(red, alpha), alpha])),
        PixelFormat::Undefined
        | PixelFormat::Index1
        | PixelFormat::Index4
        | PixelFormat::Index8
        | PixelFormat::Gray16
        | PixelFormat::Rgb555
        | PixelFormat::Rgb565
        | PixelFormat::Argb1555
        | PixelFormat::Rgb24
        | PixelFormat::Rgb32
        | PixelFormat::Argb32
        | PixelFormat::Pargb32
        | PixelFormat::Cmyk32 => None,
    }
}

/// 並び `format` の画素の値 `value` の、不透明度を掛けない 8 ビットずつの色。
///
/// # 契約
/// - 拒む: 灰色・四色・決まっていない並びなら `None`
/// - 後: パレットの番号なら `palette` の色 (無い番号は不透明な黒)、不透明度の無い並びでは 255 @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどの値でも
#[flux_rs::spec(fn(PixelFormat, u64, &Palette) -> Option<Color>)]
pub(super) fn color_of(format: PixelFormat, value: u64, palette: &Palette) -> Option<Color> {
    let [blue, green, red, alpha, ..] = value.to_le_bytes();
    match format {
        PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 => Some(palette.color(blue)),
        PixelFormat::Rgb555 => Some([from_five(blue), from_five(byte_at(value, 5)), from_five(byte_at(value, 10)), 255]),
        PixelFormat::Rgb565 => Some([from_five(blue), from_six(byte_at(value, 5)), from_five(byte_at(value, 11)), 255]),
        PixelFormat::Argb1555 => Some([from_five(blue), from_five(byte_at(value, 5)), from_five(byte_at(value, 10)), if green & 0x80 == 0 { 0 } else { 255 }]),
        PixelFormat::Rgb24 | PixelFormat::Rgb32 => Some([blue, green, red, 255]),
        PixelFormat::Argb32 => Some([blue, green, red, alpha]),
        PixelFormat::Pargb32 => Some([unmultiplied(blue, alpha), unmultiplied(green, alpha), unmultiplied(red, alpha), alpha]),
        PixelFormat::Rgb48 | PixelFormat::Argb64 | PixelFormat::Pargb64 => {
            let [blue, green, red, alpha] = wide_color(format, value)?;
            Some([narrowed(blue), narrowed(green), narrowed(red), narrowed_alpha(alpha)])
        }
        PixelFormat::Undefined | PixelFormat::Gray16 | PixelFormat::Cmyk32 => None,
    }
}

/// 不透明度を掛けない 8 ビットずつの色の、並び `format` の画素の値。パレットの番号は `nearest` が決める。
///
/// # 契約
/// - 拒む: 灰色・四色・決まっていない並びか、`nearest` が決められなければ `None`
/// - 後: 5・6 ビットの並びと 1 ビットの不透明度は上のビットを残す。[`PixelFormat::Rgb32`] は不透明度も残す @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色の値はどの値でも
#[flux_rs::spec(fn<F>(PixelFormat, Color, F) -> Option<u64>)]
pub(super) fn value_of<F: FnOnce(Color) -> Option<u8>>(format: PixelFormat, color: Color, nearest: F) -> Option<u64> {
    let [blue, green, red, alpha] = color;
    let packed = |blue: u8, green: u8, red: u8, alpha: u8| u64::from(u32::from_le_bytes([blue, green, red, alpha]));
    match format {
        PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 => nearest(color).map(u64::from),
        PixelFormat::Rgb555 => Some(u64::from(red >> 3) << 10 | u64::from(green >> 3) << 5 | u64::from(blue >> 3)),
        PixelFormat::Rgb565 => Some(u64::from(red >> 3) << 11 | u64::from(green >> 2) << 5 | u64::from(blue >> 3)),
        PixelFormat::Argb1555 => Some(u64::from(alpha >> 7) << 15 | u64::from(red >> 3) << 10 | u64::from(green >> 3) << 5 | u64::from(blue >> 3)),
        PixelFormat::Rgb24 => Some(packed(blue, green, red, 0)),
        PixelFormat::Rgb32 | PixelFormat::Argb32 => Some(packed(blue, green, red, alpha)),
        PixelFormat::Pargb32 => Some(packed(premultiplied(blue, alpha), premultiplied(green, alpha), premultiplied(red, alpha), alpha)),
        PixelFormat::Rgb48 | PixelFormat::Argb64 | PixelFormat::Pargb64 => from_wide_color(format, [widened(blue), widened(green), widened(red), widened_alpha(alpha)]),
        PixelFormat::Undefined | PixelFormat::Gray16 | PixelFormat::Cmyk32 => None,
    }
}

/// 画素を写す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win::gdiplus) enum Way {
    /// 絵から読む。
    Read,
    /// 絵へ書く。
    Write,
}

/// 並び `from` の画素の値 `value` を、並び `to` の値にする。`from` のパレットは `palette`、`to` の番号は `nearest` が決める。
///
/// # 契約
/// - 拒む: 並びが違うか書くとき、どちらかが灰色・四色・決まっていない並びか、`nearest` が決められなければ `None`
/// - 後: 同じ並びなら `value` のままで、書くときだけ、番号は色から選び直し、[`PixelFormat::Rgb32`] の使わないバイトは 255 にする。[`PixelFormat::Pargb32`] から不透明度の無い 16・24・32 ビットの並びへは、掛けた色をそのまま渡す @kani(gdiplus_same_format_keeps_pixels) @test(sake::guests gdipconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどの値でも
#[flux_rs::spec(fn<F>(Way, (PixelFormat, &Palette), PixelFormat, u64, F) -> Option<u64>)]
pub(in crate::win::gdiplus) fn turned<F: FnOnce(Color) -> Option<u8>>(way: Way, (from, palette): (PixelFormat, &Palette), to: PixelFormat, value: u64, nearest: F) -> Option<u64> {
    let kept = !from.indexed() && !matches!(from, PixelFormat::Rgb32 | PixelFormat::Undefined | PixelFormat::Gray16 | PixelFormat::Cmyk32);
    if from == to && (way == Way::Read || kept) {
        return Some(value);
    }
    if let Some(color) = wide_color(from, value)
        && let Some(value) = from_wide_color(to, color)
    {
        return Some(value);
    }
    let over_black = from == PixelFormat::Pargb32 && matches!(to, PixelFormat::Rgb555 | PixelFormat::Rgb565 | PixelFormat::Rgb24 | PixelFormat::Rgb32);
    let color = color_of(if over_black { PixelFormat::Argb32 } else { from }, value, palette)?;
    value_of(to, color, nearest)
}
