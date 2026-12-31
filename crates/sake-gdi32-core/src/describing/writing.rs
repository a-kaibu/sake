//! 種類ごとの構造体の書き方。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::{BITMAP_LEN, DIBSECTION_LEN, Describing, Form, LOGBRUSH_LEN, LOGPEN_LEN, Objects, OBJECT_LEN, refused};
use crate::cases::Gdi32Case;
use crate::colorspace::{self, ColorSpace};
use crate::dc::Hgdi;
use crate::faces::Field;
use crate::family::Family;
use crate::logfont::Font;
use crate::logfont::written::{self, NARROW_LEN, WIDE_LEN, WIDE_RECORD_LEN};
use crate::tools::brush::Brush;
use crate::tools::pen::Pen;

/// ブラシの GetObjectA で測った最も小さい大きさ。
const MEASURED_BRUSH: u32 = 8;
/// 色空間の GetObjectA で測った大きさ (NULL の 0 と 124)。
const MEASURED_COLORSPACE: [u32; 2] = [0, 124];

/// `bytes` をゲストの `out` へ書く。
fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(out, bytes).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnwritableOut))
}

/// LOGFONTA か LOGFONTW の大きさ。
pub(super) const fn logfont_len(form: Form) -> u32 {
    match form {
        Form::Ansi => NARROW_LEN,
        Form::Wide => WIDE_LEN,
    }
}

/// 消したオブジェクト (guest/gdigone.golden)。何も書かず、ビットマップとパレットは最後のエラーを変えずに 0、ブラシと
/// ペンは ERROR_INVALID_PARAMETER で 0。出力先が NULL で大きさ 0 なら種類の大きさ (ビットマップ 24、ブラシ 12、ペン 16、
/// パレット 2。ExtCreatePen のペンは ERROR_INVALID_PARAMETER で 0)。領域と DC はどちらも ERROR_INVALID_HANDLE で 0。GDI の
/// オブジェクトでない値は最後のエラーを変えずに 0。
pub(super) fn gone(table: &dyn Objects, object: Hgdi, size: u32, out: Va) -> Result<Answer, Halt> {
    let Some(family) = table.gone_family(object) else {
        return Ok(Answer::new(0));
    };
    if out.get() == 0 && size != 0 {
        return Err(refused(Gdi32Case::NullOutNonzeroSize));
    }
    let (length, error) = match family {
        Family::Bitmap => (BITMAP_LEN, None),
        Family::Palette => (OBJECT_LEN, None),
        Family::Brush => (LOGBRUSH_LEN, Some(WinError::INVALID_PARAMETER)),
        Family::Region => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        Family::Dc if table.deleted_dc(object) => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        Family::Other => (LOGPEN_LEN, Some(WinError::INVALID_PARAMETER)),
        Family::ExtPen => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        Family::Dc | Family::Metafile => return Err(refused(Gdi32Case::NotDcOrGdiObject)),
    };
    Ok(match error {
        _ if out.get() == 0 => Answer::new(length),
        Some(error) => Answer::fail(error, 0),
        None => Answer::new(0),
    })
}

/// ビットマップ: BITMAP の 6 語 `words` と、DIB なら DIBSECTION の残り `rest`。出力先が NULL なら大きさによらず 24。大きさが
/// 24 より小さければ何も書かずに 0。`rest` があり大きさが 84 以上なら DIBSECTION を書いて 84、他は BITMAP を書いて 24。
pub(super) fn bitmap(guest: &mut Guest<'_>, (words, rest): (&[u32; 6], Option<[u32; 15]>), size: u32, out: Va) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(BITMAP_LEN));
    }
    if size < BITMAP_LEN {
        return Ok(Answer::new(0));
    }
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    match rest {
        Some(rest) if size >= DIBSECTION_LEN => {
            bytes.extend(rest.iter().flat_map(|word| word.to_le_bytes()));
            put(guest, out, &bytes)?;
            Ok(Answer::new(DIBSECTION_LEN))
        }
        Some(_) | None => {
            put(guest, out, &bytes)?;
            Ok(Answer::new(BITMAP_LEN))
        }
    }
}

/// ブラシ: LOGBRUSH (型、色、ハッチ) の 12 バイトを大きさの分まで書いて 12 (出力先が NULL でも 12)。
pub(super) fn brush(guest: &mut Guest<'_>, (brush, tile_style): (Brush, Option<u32>), size: u32, out: Va) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(LOGBRUSH_LEN));
    }
    if size != 0 && size < MEASURED_BRUSH {
        return Err(refused(Gdi32Case::BrushSizeBelow8));
    }
    let words = match brush {
        Brush::Solid(color) => [0, color.word(), 0],
        Brush::Hollow => [1, 0, 0],
        Brush::Hatch(color, style) => [2, color.word(), style],
        // lbHatch は、窓の外のカーネルの物の番号 (0 でないことだけを測った)。
        Brush::Tile(handle) => [tile_style.ok_or(Halt::Broken(sake_core::end::Broken::State("ブラシの模様")))?, 0, handle.0],
    };
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).zip(0..size).map(|(byte, _)| byte).collect();
    put(guest, out, &bytes)?;
    Ok(Answer::new(LOGBRUSH_LEN))
}

/// ペン: ExtCreatePen のペンは EXTLOGPEN (全体より小さい出力先は 0)、他は LOGPEN の 16 バイト (大きさ 0 の出力先は
/// ERROR_NOACCESS、guest/objectw.golden の pen。16 より小さければ 0)。
pub(super) fn pen(guest: &mut Guest<'_>, pen: Pen, size: u32, out: Va) -> Result<Answer, Halt> {
    if pen.ext {
        let bytes = pen.extlogpen();
        let length = u32::clamped(bytes.len());
        if out.get() == 0 {
            return Ok(Answer::new(length));
        }
        if size < length {
            return Ok(Answer::new(0));
        }
        put(guest, out, &bytes)?;
        return Ok(Answer::new(length));
    }
    if out.get() == 0 {
        return Ok(Answer::new(LOGPEN_LEN));
    }
    if size == 0 {
        return Ok(Answer::fail(WinError::EMPTY_PEN_ROOM, 0));
    }
    if size < LOGPEN_LEN {
        return Ok(Answer::new(0));
    }
    put(guest, out, &pen.logpen())?;
    Ok(Answer::new(LOGPEN_LEN))
}

/// フォント: 出力先が NULL なら大きさによらず A は 60、W は 92。大きさ 0 は何も書かずに 0。A は
/// [`written::narrow_writes`]、W は ENUMLOGFONTEXDVW を大きさの分まで (356 まで) 書いて、書いた大きさを返す。
pub(super) fn font(lent: &mut Describing<'_>, form: Form, font: &Font, size: u32, out: Va) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(logfont_len(form)));
    }
    if size == 0 {
        return Ok(Answer::new(0));
    }
    let written = font.written().copied().absent_with(Absent::Unset, || written::narrow_made(font.face(), lent.code_page));
    let (writes, answer) = match form {
        Form::Ansi => written::narrow_writes(*font.header(), font.face(), &written, size, lent.code_page).map_err(refused)?,
        Form::Wide => {
            let len = size.min(WIDE_RECORD_LEN);
            (vec![(0, written.record(*font.header()).into_iter().zip(0..len).map(|(byte, _)| byte).collect())], len)
        }
    };
    for (at, bytes) in writes {
        put(&mut lent.guest, Va::new(Field { base: out.get(), offset: at }.address()), &bytes)?;
    }
    Ok(Answer::new(answer))
}

/// 色空間。出力先が NULL か大きさが構造体に足りなければ ERROR_INSUFFICIENT_BUFFER で 0。足りれば LOGCOLORSPACE を書いて
/// sRGB のプロファイルの名前を求める。返す値は W は大きさ、A は 0 (A の構造体を書いても 0) (guest/objectw.golden)。
pub(super) fn color_space(lent: &mut Describing<'_>, form: Form, space: &ColorSpace, size: u32, out: Va) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    if !MEASURED_COLORSPACE.contains(&size) && size != colorspace::LENGTH_A && size != colorspace::LENGTH_W {
        return Err(refused(Gdi32Case::ColorSpaceOtherSize));
    }
    let room = match form {
        Form::Ansi => colorspace::LENGTH_A,
        Form::Wide => colorspace::LENGTH_W,
    };
    if size < room {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    put(&mut lent.guest, out, &colorspace::log_bytes(space, form == Form::Wide))?;
    let value = if form == Form::Wide { size } else { 0 };
    if space.profiled() && lent.table.first_profile_name() {
        return Ok(Answer::fail(WinError::FILE_NOT_FOUND, value));
    }
    Ok(Answer::new(value))
}
