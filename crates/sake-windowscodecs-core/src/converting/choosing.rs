//! 変換のディザと色の選び方。

use sake_image::{Dither, Format, Palette, Predefined};

use super::Shown;
use super::initializing::Asked;
use crate::palette::predefined_of;
use crate::refusal::Refusal;

/// 頼まれたディザ。CMYK の源を bgra32 にするだけなら、ディザとパレットの種類を見ない。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument`
/// - 後: 変換に使うディザ @test(sake_windowscodecs_core::converting::tests::an_inked_source_ignores_the_dither) @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
pub const fn chosen_dither(from: Format, to: Format, asked: Asked) -> Result<Dither, Refusal> {
    let unseen = matches!((from, to), (Format::Cmyk32, Format::Bgra32));
    match (asked.kind <= 12, Dither::of(asked.dither)) {
        (true, Some(dither)) => Ok(dither),
        _ if unseen => Ok(Dither::None),
        _ => Err(Refusal::InvalidArgument),
    }
}

/// 中央値分割のパレットに、しきい値があれば透明な黒を足す源の形式か (アルファを持つか、索引か、bgra32 にしてから読む CMYK)。
///
/// # 契約
/// - 後: 足すなら真 @test(sake_windowscodecs_core::converting::tests::an_inked_source_ignores_the_dither) @test(sake::guests wicguestcutclear::the_default_host_matches_windows)
#[must_use]
pub const fn clears(format: Format) -> bool {
    match format {
        Format::Bgra32 | Format::Pbgra32 | Format::Rgba32 | Format::Prgba32 | Format::Rgba64 | Format::Alpha8 | Format::Index(_) | Format::Cmyk32 => true,
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Rgb32 | Format::Rgb48 => false,
    }
}

/// 索引の形式へ変えるときの色 (`most` 色まで) と CopyPalette の答え。渡したパレット `given` が先で、次に種類 1 は絵の色から
/// 選んだ `picked` (まだ無ければ `None` を返す)、ほかの種類は決まったパレット。
///
/// # 契約
/// - 拒む: パレットを渡さずに種類が 0 か、決まったパレットの色が `most` 色より多ければ `InvalidArgument`
/// - 後: `most` 色より多い渡されたパレットは切り詰めた写しを使う @test(sake_windowscodecs_core::converting::tests::a_given_palette_is_cut_to_the_format) @test(sake::guests wicpalette::the_default_host_matches_windows)
pub fn target_colors(asked: Asked, most: usize, given: Option<&Palette>, picked: Option<Palette>) -> Result<Option<(Palette, Shown)>, Refusal> {
    if let Some(palette) = given {
        // 渡したパレットは、決まったパレットの色でも、渡した色として扱う (並べるディザを受けない)。
        let kept = palette.colors().iter().copied().take(most).collect();
        let cut = Palette::custom(kept).ok_or(Refusal::InvalidArgument)?;
        let shown = if palette.colors().len() > most { Shown::Own(cut.clone()) } else { Shown::Given(asked.palette) };
        return Ok(Some((cut, shown)));
    }
    if asked.kind == 1 {
        return Ok(picked.map(|palette| (palette.clone(), Shown::Own(palette))));
    }
    let palette: Predefined = predefined_of(asked.kind).ok_or(Refusal::InvalidArgument)?;
    let palette = Palette::predefined(palette, false);
    if palette.colors().len() > most {
        return Err(Refusal::InvalidArgument);
    }
    Ok(Some((palette.clone(), Shown::Own(palette))))
}
