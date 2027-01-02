//! 源の画素から、書き出す形式の画素への読み替え。Windows の出力を測った組だけを読み替える。

use sake_image::{Conversion, Format};
use sake_winapi::step::Halt;

use crate::cases::WindowscodecsCase;
use crate::encoder::Chosen;
use crate::format::format_of;

/// WriteSource が画素を読み替えられる形式。Windows の出力を測ったものに限る。
fn measured(format: Format) -> Result<Format, Halt> {
    match format {
        Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 => Ok(format),
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Alpha8 | Format::Index(_) => {
            Err(Halt::Refused(WindowscodecsCase::EncoderSource.into()))
        }
    }
}

/// 源の画素から、書き出す形式の画素にする方法。
pub(super) enum Convert {
    /// 同じ形式なので、そのまま。
    Same,
    /// 読み替える。
    By(Conversion),
}

impl Convert {
    /// 幅 `width` の一行 `line` を、`out` にする。
    pub(super) fn row(&self, width: u32, line: &[u8], out: &mut [u8]) {
        match self {
            Convert::Same => out.iter_mut().zip(line).for_each(|(to, &from)| *to = from),
            Convert::By(conversion) => conversion.row(width, line, out),
        }
    }
}

/// パレットの無い形式。PNG は、同じ形式ならどれもそのまま書く。
pub(super) const fn plain(format: Format) -> bool {
    !matches!(format, Format::Index(_))
}

/// 源の形式 `from` の画素を、書き出す形式 `to` にする方法。
pub(super) fn conversion(from: Format, to: Chosen) -> Result<Convert, Halt> {
    let unmeasured = || Halt::Refused(WindowscodecsCase::EncoderSource.into());
    let to_format = format_of(to.guid()).ok_or_else(unmeasured)?;
    if matches!(to, Chosen::Png(_) | Chosen::Jpeg(_)) && from == to_format && plain(from) {
        return Ok(Convert::Same);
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
