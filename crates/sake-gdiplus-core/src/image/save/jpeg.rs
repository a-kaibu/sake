//! JPEG の符号化器の引数と中身 (guest/gdipjpg.golden)。

use sake_gdiplus_rules::loaded::RawFormat;
use sake_gdiplus_rules::pixel::jpeg::{self, Entry, Parameter, Quality};
use sake_geom::Size;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::contents;
use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed};
use crate::image::leave::lost;
use crate::image::sole::place;

fn unmeasured() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredSave.into())
}

/// 引数 `params` の画質。個数が 0 か画質の値の形が違えば `None` (InvalidParameter)。画素から作った絵と BMP から読んだ絵の、
/// 貸し出していないものの他と、測っていない引数は `UnmeasuredSave`。
pub(super) fn asked(state: &mut State<'_>, image: u32, params: Va) -> Result<Option<Quality>, Halt> {
    let Ok((_, sheet)) = keyed(state.images, state.sheets, image)? else { return Err(Halt::Broken(lost())) };
    if sheet.loan.is_some() || !matches!(sheet.raw, RawFormat::Memory | RawFormat::Bmp) || jpeg::row(sheet.plane.format, &[0; 8], 1).is_none() {
        return Err(unmeasured());
    }
    if params.get() == 0 {
        return Ok(Some(Quality::default()));
    }
    let [count] = state.guest.words::<1>(params)?;
    if count == 0 {
        return Ok(None);
    }
    if count != 1 {
        return Err(unmeasured());
    }
    // 個数の後に、GUID・値の数・型・値の番地が並ぶ。
    let [_, first, second, third, fourth, number, kind, value] = state.guest.words::<8>(params)?;
    let mut id = [0; 16];
    for (at, word) in id.as_chunks_mut::<4>().0.iter_mut().zip([first, second, third, fourth]) {
        *at = word.to_le_bytes();
    }
    match jpeg::entry(Parameter { id, number, kind }) {
        Entry::Default => Ok(Some(Quality::default())),
        Entry::Invalid => Ok(None),
        Entry::Unmeasured => Err(unmeasured()),
        Entry::Quality => {
            let [value] = state.guest.words::<1>(Va::new(value))?;
            Ok(Some(Quality::from_value(value.cast_signed())))
        }
    }
}

/// 絵 `image` を画質 `quality` の JPEG のファイルにした中身。
pub(super) fn file_of(state: &mut State<'_>, image: u32, quality: Quality) -> Result<Vec<u8>, Halt> {
    let (dpi, plane, _) = contents(state, image)?;
    let mut rows = Vec::new();
    for y in 0..plane.height {
        let source = state.guest.read_vec(place(&plane, 0, y), plane.span(plane.width))?;
        rows.extend(jpeg::row(plane.format, &source, plane.width).ok_or_else(unmeasured)?);
    }
    jpeg::file(Size { width: plane.width, height: plane.height }, dpi, quality, &rows).ok_or_else(unmeasured)
}
