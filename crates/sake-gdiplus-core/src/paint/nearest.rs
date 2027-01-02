//! `GdipGetNearestColor`。

use sake_gdiplus_rules::graphics::Target;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::GpGraphics;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::image::calls::keyed;
use crate::objects::{answer, held, words};
use crate::paint::State;

/// `GdipGetNearestColor(描く先, 色の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、絵でない描く先は `UnmeasuredNearest`
/// - 後: 描く先か出力先が NULL なら InvalidParameter。16 ビットの色の絵は色の下位を落として不透明にし、他は色をそのまま残して Ok @test(sake::guests gdiphit::the_default_host_matches_windows)
pub fn get_nearest_color(mut state: State<'_>, (graphics, color): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if color.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let target = match held(state.image.graphics, graphics.0)? {
        Ok(found) => found.target,
        Err(status) => return Ok(answer(status)),
    };
    let Target::Image(image) = target else { return Err(Halt::Refused(GdiplusCase::UnmeasuredNearest.into())) };
    let format = match keyed(state.image.images, state.image.sheets, image)? {
        Ok((_, sheet)) => sheet.plane.format,
        Err(status) => return Ok(answer(status)),
    };
    let [argb] = words::<1>(&mut state.image.guest, color)?;
    let near = match format {
        PixelFormat::Rgb565 => 0xff00_0000 | (argb & 0x00f8_fcf8),
        PixelFormat::Rgb555 => 0xff00_0000 | (argb & 0x00f8_f8f8),
        PixelFormat::Undefined | PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 | PixelFormat::Gray16 | PixelFormat::Argb1555 | PixelFormat::Rgb24 | PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Rgb48 | PixelFormat::Argb64 | PixelFormat::Pargb64 | PixelFormat::Cmyk32 => argb,
    };
    state.image.guest.write(color, &near.to_le_bytes())?;
    Ok(answer(Status::Ok))
}
