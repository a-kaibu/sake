//! 画素の値と色の間の変換。

use super::*;

/// 16 ビットの色の並び `format` の画素を、不透明度を掛けない 16 ビットずつの色にする。
///
/// # 契約
/// - 拒む: 16 ビットの色の並びでなければ `None`
/// - 後: 色の値は 8 ビットを経ずにそのまま。不透明度の無い並びでは 8192 @test(sake::guests gdipconv::the_default_host_matches_windows)
pub(super) fn wide_color(format: PixelFormat, value: u64) -> Option<[u16; 4]> {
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
pub(super) fn from_wide_color(format: PixelFormat, [blue, green, red, alpha]: [u16; 4]) -> Option<u64> {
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
#[must_use]
pub fn color_of(format: PixelFormat, value: u64, palette: &Palette) -> Option<Color> {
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
pub fn value_of<F: FnOnce(Color) -> Option<u8>>(format: PixelFormat, color: Color, nearest: F) -> Option<u64> {
    let [blue, green, red, alpha] = color;
    let packed = |blue: u8, green: u8, red: u8, alpha: u8| u64::from(u32::from_le_bytes([blue, green, red, alpha]));
    match format {
        PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 => nearest(color).map(u64::from),
        PixelFormat::Rgb555 => Some(u64::from(red >> 3) << 10 | u64::from(green >> 3) << 5 | u64::from(blue >> 3)),
        PixelFormat::Rgb565 => Some(u64::from(red >> 3) << 11 | u64::from(green >> 2) << 5 | u64::from(blue >> 3)),
        PixelFormat::Argb1555 => Some(u64::from(alpha >> 7) << 15 | u64::from(red >> 3) << 10 | u64::from(green >> 3) << 5 | u64::from(blue >> 3)),
        PixelFormat::Rgb24 => Some(packed(blue, green, red, 0)),
        PixelFormat::Rgb32 | PixelFormat::Argb32 => Some(packed(blue, green, red, alpha)),
        PixelFormat::Pargb32 => Some(packed(premultiplied(blue, Alpha(alpha)), premultiplied(green, Alpha(alpha)), premultiplied(red, Alpha(alpha)), alpha)),
        PixelFormat::Rgb48 | PixelFormat::Argb64 | PixelFormat::Pargb64 => from_wide_color(format, [widened(blue), widened(green), widened(red), widened_alpha(alpha)]),
        PixelFormat::Undefined | PixelFormat::Gray16 | PixelFormat::Cmyk32 => None,
    }
}

/// 画素を写す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Way {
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
pub fn turned<F: FnOnce(Color) -> Option<u8>>(way: Way, (from, palette): (PixelFormat, &Palette), to: PixelFormat, value: u64, nearest: F) -> Option<u64> {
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
