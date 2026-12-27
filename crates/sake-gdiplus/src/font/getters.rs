//! フォントの属性を尋ねる関数。

use super::*;

/// `GdipGetFamily(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は族のポインタ (借りは増えない)を書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
pub(super) fn get_family(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFamily", font.0, out, |font: &Font| Ok(font.family))
}

/// `GdipGetFontHeight(フォント, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`cells_of`] と [`objects::held_object`] の拒むもの、World と Pixel の他の単位で描く先が NULL なら `NullGraphics` の `End` (Windows は落ちる)
/// - 後: フォントか出力先が NULL なら InvalidParameter。他は、描く先の長さの単位での行の高さを書いて Ok。World と Pixel の単位は描く先によらない @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetFontHeight";
    let (font, cells) = match cells_of(ctx, API, font.0, out)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let dots = if font.length().per_inch().is_none() {
        Real::ONE
    } else {
        let Ok(graphics) = objects::held_object::<Graphics>(ctx, API, graphics.0)? else { return Err(unsupported(API, GdiplusCase::NullGraphics)) };
        graphics.page.dots()
    };
    give_handle(ctx, cells.height(font.sized(dots)).bits(), out)
}

/// `GdipGetFontHeightGivenDPI(フォント, 一インチの画素の数, 出力先)`。
///
/// # 契約
/// - 拒む: [`cells_of`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter。他は画素の行の高さを書いて Ok。World と Pixel の単位は一インチの画素の数によらない @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Real, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_height_given_dpi(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, dpi, out): (GpFont, Real, Va)) -> Result<Reply, End> {
    let (font, cells) = match cells_of(ctx, "GdipGetFontHeightGivenDPI", font.0, out)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let size = font.length().pixels(dpi).absent(Absent::NotFound, font.size);
    give_handle(ctx, cells.height(size).bits(), out)
}

/// `GdipGetFontSize(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は大きさを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontSize", font.0, out, |font: &Font| Ok(font.size.bits()))
}

/// `GdipGetFontStyle(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は書式を書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_style(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontStyle", font.0, out, |font: &Font| Ok(font.style))
}

/// `GdipGetFontUnit(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は単位を書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontUnit", font.0, out, |font: &Font| Ok(font.unit))
}

/// `GdipGetLogFontA(フォント, 描く先, LOGFONTA の出力先)`。
///
/// # 契約
/// - 拒む: [`logfont::tell_logfont`] の拒むもの
/// - 後: LOGFONTA についての [`logfont::tell_logfont`] の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_log_font_a(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Reply, End> {
    logfont::tell_logfont(ctx, "GdipGetLogFontA", (font.0, graphics.0, out), logfont::write_narrow)
}

/// `GdipGetLogFontW(フォント, 描く先, LOGFONTW の出力先)`。
///
/// # 契約
/// - 拒む: [`logfont::tell_logfont`] の拒むもの
/// - 後: LOGFONTW についての [`logfont::tell_logfont`] の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_log_font_w(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Reply, End> {
    logfont::tell_logfont(ctx, "GdipGetLogFontW", (font.0, graphics.0, out), logfont::write_wide)
}
