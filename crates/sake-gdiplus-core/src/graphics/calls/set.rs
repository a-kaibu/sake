//! 描き方の設定を替える関数。

use sake_gdiplus_rules::page::Page;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, EnumNumber, GpGraphics, Number};
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::cases::GdiplusCase;
use crate::objects::held;

/// `GdipSetCompositingMode(描く先, 合成の仕方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL なら InvalidParameter。合成の仕方は、どの番号も持って Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_compositing_mode(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.mode = value.0;
        Ok(())
    })
}

/// `GdipSetCompositingQuality(描く先, 色の混ぜ方の質)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。色の混ぜ方の質は、どの番号も持って Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_compositing_quality(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.quality = value.0;
        Ok(())
    })
}

/// `GdipSetInterpolationMode(描く先, 補間の仕方)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_interpolation` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_interpolation_mode(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| held.set_interpolation(value.0))
}

/// `GdipSetPageScale(描く先, 倍率)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_scale` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_page_scale(mut state: State<'_>, (graphics, value): (GpGraphics, Real)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| held.set_scale(value))
}

/// `GdipSetPageUnit(描く先, 長さの単位)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_unit` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_page_unit(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    if let Ok(held) = held(state.graphics, graphics.0)?
        && !held.converts(value.0)
    {
        return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
    }
    state.adjust(graphics, |held| held.set_unit(value.0))
}

/// `GdipSetRenderingOrigin(描く先, x, y)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は網かけと誤差の散らしの原点を替えて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_rendering_origin(mut state: State<'_>, (graphics, x, y): (GpGraphics, Coord, Coord)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.origin = [x.0, y.0].map(i32::cast_unsigned);
        Ok::<(), Status>(())
    })
}

/// `GdipSetSmoothingMode(描く先, 縁の滑らかさ)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_smoothing` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_smoothing_mode(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| held.set_smoothing(value.0))
}

/// `GdipSetPixelOffsetMode(描く先, 画素の中心のずらし方)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_offset` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_pixel_offset_mode(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| held.set_offset(value.0))
}

/// `GdipSetTextContrast(描く先, 文字の濃さの強め方)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_contrast` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_text_contrast(mut state: State<'_>, (graphics, value): (GpGraphics, Number)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| held.set_contrast(value.0))
}

/// `GdipSetTextRenderingHint(描く先, 文字の滑らかさ)`。
///
/// # 契約
/// - 拒む: [`set_compositing_mode`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter。他は `Graphics::set_hint` の答え @test(sake_gdiplus_core::graphics::calls::tests::a_setting_written_is_read_back)
pub fn set_text_rendering_hint(mut state: State<'_>, (graphics, value): (GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| held.set_hint(value.0))
}

/// `GdipResetPageTransform(描く先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL なら InvalidParameter、他は長さの単位を Display、倍率を 1 にして Ok @test(sake::guests gdiphit::the_default_host_matches_windows)
pub fn reset_page_transform(mut state: State<'_>, (graphics,): (GpGraphics,)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.page = Page::FIRST;
        Ok::<(), Status>(())
    })
}
