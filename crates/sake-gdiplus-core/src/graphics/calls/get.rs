//! 描き方の設定を読む関数。

use sake_gdiplus_rules::status::Status;
use sake_winapi::args::GpGraphics;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::objects::{answer, held};

/// `GdipGetCompositingMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は合成の仕方を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_compositing_mode(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.mode)
}

/// `GdipGetCompositingQuality(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は色の混ぜ方の質を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_compositing_quality(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.quality)
}

/// `GdipGetInterpolationMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は補間の仕方の番号を書いて Ok。出力先は NULL でも確かめずに書いて access violation @test(sake_gdiplus_core::graphics::calls::tests::only_the_interpolation_mode_skips_the_null_check)
pub fn get_interpolation_mode(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    let mode = match held(state.graphics, graphics.0)? {
        Ok(held) => held.interpolation,
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &mode.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetPageScale(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は倍率を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_page_scale(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.page.scale.bits())
}

/// `GdipGetPageUnit(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は長さの単位を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_page_unit(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.page.unit.number())
}

/// `GdipGetDpiX(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は描く先の横の dpi を書いて Ok @test(sake::guests gdipraw::the_default_host_matches_windows)
pub fn get_dpi_x(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.dpi.dots()[0].bits())
}

/// `GdipGetDpiY(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は描く先の縦の dpi を書いて Ok @test(sake::guests gdipraw::the_default_host_matches_windows)
pub fn get_dpi_y(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.dpi.dots()[1].bits())
}

/// `GdipGetRenderingOrigin(描く先, x の出力先, y の出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: どれかが NULL なら InvalidParameter、他は原点を x、y の順に書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_rendering_origin(mut state: State<'_>, (graphics, across, down): (GpGraphics, Va, Va)) -> Result<Answer, Halt> {
    if across.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let [x, y] = match held(state.graphics, graphics.0)? {
        Ok(held) => held.origin,
        Err(status) => return Ok(answer(status)),
    };
    if down.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    state.guest.write(across, &x.to_le_bytes())?;
    state.guest.write(down, &y.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetSmoothingMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は縁の滑らかさを書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_smoothing_mode(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.smoothing)
}

/// `GdipGetPixelOffsetMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は画素の中心のずらし方を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_pixel_offset_mode(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.offset)
}

/// `GdipGetTextContrast(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は文字の濃さの強め方を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_text_contrast(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.contrast)
}

/// `GdipGetTextRenderingHint(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_compositing_mode`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は文字の滑らかさを書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn get_text_rendering_hint(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    state.tell(graphics, out, |held| held.hint)
}
