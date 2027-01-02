//! 絵の元の形式を答える関数。

use sake_gdiplus_rules::status::Status;
use sake_winapi::args::GpImage;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calls::State;
use crate::image::leave::lost;
use crate::objects::{answer, held};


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
