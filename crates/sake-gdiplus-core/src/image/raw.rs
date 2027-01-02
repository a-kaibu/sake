//! 絵の元の形式と範囲を答える関数。

use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::GpImage;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calls::{State, keyed};
use crate::image::leave::lost;
use crate::objects::{answer, held};


/// `GpUnit` の画素。
const UNIT_PIXEL: u32 = 2;

/// `GdipGetImageBounds(絵, 範囲の出力先, 単位の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: どれかが NULL なら InvalidParameter、他は 0、0、幅、高さと、単位の画素 (2) を書いて Ok @test(sake::guests gdipbnd::the_default_host_matches_windows)
pub fn get_image_bounds(mut state: State<'_>, (image, rect, unit): (GpImage, Va, Va)) -> Result<Answer, Halt> {
    if rect.get() == 0 || unit.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (_, sheet) = match keyed(state.images, state.sheets, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let sides = [sheet.plane.width, sheet.plane.height].map(|side| Real::from_int(side.cast_signed()));
    let mut bytes = Vec::new();
    for value in [Real::ZERO, Real::ZERO, sides[0], sides[1]] {
        bytes.extend(value.bits().to_le_bytes());
    }
    state.guest.write(rect, &bytes)?;
    state.guest.write(unit, &UNIT_PIXEL.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetImageRawFormat(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は形式の GUID を書いて Ok @test(sake::guests gdipraw::the_default_host_matches_windows)
pub fn get_raw_format(mut state: State<'_>, (image, out): (GpImage, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let key = match held(state.images, image.0)? {
        Ok(image) => image.sheet,
        Err(status) => return Ok(answer(status)),
    };
    let Some(sheet) = state.sheets.held.get(&key) else { return Err(Halt::Broken(lost())) };
    state.guest.write(out, &sheet.raw.guid())?;
    Ok(answer(Status::Ok))
}
