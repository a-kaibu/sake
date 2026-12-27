//! 単色とハッチの筆の関数。

use super::*;

/// `value` が無ければ、他の種類の筆を渡した使い方として止める。
pub(super) fn of_kind<T>(api: &'static str, value: Option<T>) -> Result<T, End> {
    value.ok_or(unsupported(api, GdiplusCase::AnotherBrush))
}

/// `GdipCreateSolidFill(色, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は色 (ARGB) をそのまま持つ一色の筆のポインタを書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Color, Va)) -> Result<Reply, End>)]
pub(super) fn create_solid_fill(ctx: &mut Ctx<'_, '_, Gdiplus>, (color, out): (Color, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateSolidFill";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Brush::Solid { color: color.0 }, out),
    }
}

/// `GdipCreateHatchBrush(形, 線の色, 地の色, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か形の番号が 0 から 52 でなければ InvalidParameter で出力先に触れない。他は網かけの筆のポインタを書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (EnumNumber, Color, Color, Va)) -> Result<Reply, End>)]
pub(super) fn create_hatch_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (style, fore, back, out): (EnumNumber, Color, Color, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateHatchBrush";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match Hatch::of(style.0, fore.0, back.0) {
        Some(hatch) => objects::give_object(ctx, API, Brush::Hatch { color: HATCH_COLOR, hatch }, out),
        None => Ok(Status::InvalidParameter.reply()),
    }
}

/// `GdipCloneBrush(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ新しい筆 ([`Brush::copied`]) のポインタを書いて Ok。絵の筆は、絵の画素を分け合う @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn clone_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneBrush";
    match objects::held_for_output::<Brush>(ctx, API, brush.0, out)? {
        Ok(brush) => {
            if let Brush::Texture(texture) = &brush {
                share_image(ctx, texture.image)?;
            }
            objects::give_object(ctx, API, brush.copied(), out)
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipDeleteBrush(筆)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`leave_image`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、他は筆を (絵の筆なら絵も) 消して Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
pub(super) fn delete_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    const API: &str = "GdipDeleteBrush";
    match objects::held_object::<Brush>(ctx, API, brush.0)? {
        Ok(Brush::Texture(texture)) => leave_image(ctx, texture.image)?,
        Ok(Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_)) => {}
        Err(status) => return Ok(status.reply()),
    }
    objects::discard_object::<Brush>(ctx, API, brush.0)
}

/// `GdipSetSolidFillColor(筆, 色)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は筆の色の欄を替えて Ok。網かけの筆でも欄は変わるが、線の色と地の色は変わらない @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Color)) -> Result<Reply, End>)]
pub(super) fn set_solid_fill_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, color): (GpBrush, Color)) -> Result<Reply, End> {
    const API: &str = "GdipSetSolidFillColor";
    match objects::held_mut::<Brush>(ctx, API, brush.0)? {
        Ok(Brush::Solid { color: held } | Brush::Hatch { color: held, .. }) => {
            *held = color.0;
            Ok(Status::Ok.reply())
        }
        Ok(Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_)) => Err(unsupported(API, GdiplusCase::AnotherBrush)),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetBrushType(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は種類の番号 ([`Brush::kind`]) を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_brush_type(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetBrushType", brush.0, out, |brush: &Brush| Ok(brush.kind()))
}

/// `GdipGetSolidFillColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は筆の色の欄 (網かけの筆では、替えるまで 1)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_solid_fill_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetSolidFillColor";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| of_kind(API, brush.color()))
}

/// `GdipGetHatchStyle(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの形の番号 (一色の筆では 0)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_hatch_style(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetHatchStyle";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| Ok(of_kind(API, brush.hatch())?.style))
}

/// `GdipGetHatchForegroundColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの線の色 (一色の筆では不透明な黒)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_hatch_foreground_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetHatchForegroundColor";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| Ok(of_kind(API, brush.hatch())?.fore))
}

/// `GdipGetHatchBackgroundColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの地の色 (一色の筆では不透明な黒)を書いて Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_hatch_background_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetHatchBackgroundColor";
    objects::tell(ctx, API, brush.0, out, |brush: &Brush| Ok(of_kind(API, brush.hatch())?.back))
}
