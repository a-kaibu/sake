//! 源の画素から、書き出す形式の画素への読み替え。Windows の出力を測った組だけを読み替える。

use sake_image::{Conversion, Format, Palette, Turn};
use sake_winapi::step::Halt;

use crate::cases::WindowscodecsCase;
use crate::encoder::Chosen;
use crate::encoder::sourcing::grays::{Grays, Numbering, numbering};
use crate::format::format_of;
use crate::source::Objects;
use crate::source::palettes::{Found, found};

/// 測っていない源の形式の止まり方。
pub(super) fn unmeasured() -> Halt {
    Halt::Refused(WindowscodecsCase::EncoderSource.into())
}

/// WriteSource が画素を読み替えられる形式。Windows の出力を測ったものに限る。
fn measured(format: Format) -> Result<Format, Halt> {
    match format {
        Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 => Ok(format),
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Alpha8 | Format::Index(_) => {
            Err(unmeasured())
        }
    }
}

/// 源の画素から、書き出す形式の画素にする方法。
pub(super) enum Convert {
    /// 同じ形式なので、そのまま。
    Same,
    /// 読み替える。
    By(Conversion),
    /// 灰色の値をパレットの番号にする。
    Numbered(Numbering),
}

impl Convert {
    /// 幅 `width` の一行 `line` を、`out` にする。
    pub(super) fn row(&self, width: u32, line: &[u8], out: &mut [u8]) -> Result<(), Halt> {
        match self {
            Convert::Same => out.iter_mut().zip(line).for_each(|(to, &from)| *to = from),
            Convert::By(conversion) => conversion.row(width, line, out),
            Convert::Numbered(numbering) => return numbering.row(width, line, out),
        }
        Ok(())
    }
}

/// 索引の形式の源が書き出しに使うパレット。索引でない源は `None`。
///
/// # 契約
/// - 拒む: 向きを変える索引の源と、すぐには分からないパレット (無い・遅れて写すビットマップ) は止まる
/// - 後: 索引の源は、たどった先のパレット @test(sake::guests wicencidx::the_default_host_matches_windows)
pub(super) fn colors_of(objects: &Objects, at: u32, from: Format, turn: Option<Turn>) -> Result<Option<Palette>, Halt> {
    if !matches!(from, Format::Index(_)) {
        return Ok(None);
    }
    match found(objects, at)? {
        Found::Palette(palette) if turn.is_none() => Ok(Some(palette)),
        Found::Palette(_) | Found::Pending(_) | Found::Refused(_) => Err(unmeasured()),
    }
}

/// 索引の源の画素の読み替え。同じ深さの索引には番号をそのまま、ほかはパレットの色にする。
fn looked_up(from: Format, source: Option<&Palette>, to: Chosen, to_format: Format) -> Result<Convert, Halt> {
    if from == to_format {
        return Ok(Convert::Same);
    }
    let measured = match to {
        Chosen::Jpeg(_) => to_format == Format::Bgr24,
        Chosen::Bmp(_) | Chosen::Png(_) => matches!(to_format, Format::Bgr24 | Format::Bgra32),
        Chosen::Gif => false,
    };
    if !measured {
        return Err(unmeasured());
    }
    Conversion::new(from, source, to_format, None).map(Convert::By).map_err(|_| unmeasured())
}

/// 灰色の形式か。
const fn gray(format: Format) -> bool {
    matches!(format, Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16)
}

/// 灰色の源を、Windows の出力を測った色の形式か PNG の 8bppGray へ読み替えるか。
const fn colored(to: Chosen, to_format: Format) -> bool {
    matches!((to, to_format), (_, Format::Bgr24) | (Chosen::Bmp(_) | Chosen::Png(_), Format::Bgra32) | (Chosen::Png(_), Format::Gray8))
}

/// 24bppBGR と 32bppBGRA への出力を測った、不透明度か単独の不透明度や深い色の形式か。
const fn rich(format: Format) -> bool {
    matches!(format, Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Alpha8 | Format::Rgb48 | Format::Rgba64)
}

/// [`rich`] の源 `from` を読み替える書き出す形式か。アルファだけの源の JPEG は灰色。
const fn widened(from: Format, to: Chosen, to_format: Format) -> bool {
    matches!((to, to_format), (_, Format::Bgr24) | (Chosen::Bmp(_) | Chosen::Png(_), Format::Bgra32))
        || matches!((from, to, to_format), (Format::Alpha8, Chosen::Jpeg(_), Format::Gray8))
}

/// 源の形式 `from` の画素を、書き出す形式 `to` にする方法。`source` は索引の源のパレット、`grays` は灰色の源を調べた値。
pub(super) fn conversion(from: Format, (source, grays): (Option<&Palette>, Option<&Grays>), to: Chosen) -> Result<Convert, Halt> {
    if let Some(numbered) = numbering(from, to, grays) {
        return numbered;
    }
    let to_format = format_of(to.guid()).ok_or_else(unmeasured)?;
    if matches!(from, Format::Index(_)) {
        return looked_up(from, source, to, to_format);
    }
    if matches!(to, Chosen::Png(_) | Chosen::Jpeg(_)) && from == to_format {
        return Ok(Convert::Same);
    }
    if (gray(from) && colored(to, to_format)) || (rich(from) && widened(from, to, to_format)) {
        return Conversion::new(from, None, to_format, None).map(Convert::By).map_err(|_| unmeasured());
    }
    if let Chosen::Jpeg(kind) = to {
        if !kind.converts(from) {
            return Err(unmeasured());
        }
        return Conversion::new(from, None, to_format, None).map(Convert::By).map_err(|_| unmeasured());
    }
    let to_format = measured(to_format)?;
    Conversion::new(measured(from)?, None, to_format, None).map(Convert::By).map_err(|_| unmeasured())
}
