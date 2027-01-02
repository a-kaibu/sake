//! 一色と網かけの筆の関数。

use sake_gdiplus_rules::brush::{Brush, HATCH_COLOR, Hatch};
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{Color, EnumNumber, GpBrush};
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::{State, of_kind, tell};
use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, held_mut, refused};

/// `GdipCreateSolidFill(色, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は色 (ARGB) をそのまま持つ一色の筆のポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn create_solid_fill(mut state: State<'_>, (color, out): (Color, HandleOut)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => give_to(Shelf { made: state.made, table: state.brushes }, &mut state.guest, Brush::Solid { color: color.0 }, out),
    }
}

/// `GdipCreateHatchBrush(形, 線の色, 地の色, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か形の番号が 0 から 52 でなければ InvalidParameter で出力先に触れない。他は網かけの筆のポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn create_hatch_brush(mut state: State<'_>, (style, fore, back, out): (EnumNumber, Color, Color, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at()]) {
        return Ok(answer(status));
    }
    match (Hatch { style: style.0, fore: fore.0, back: back.0 }).checked() {
        Some(hatch) => give_to(Shelf { made: state.made, table: state.brushes }, &mut state.guest, Brush::Hatch { color: HATCH_COLOR, hatch }, out),
        None => Ok(answer(Status::InvalidParameter)),
    }
}

/// `GdipSetSolidFillColor(筆, 色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は筆の色の欄を替えて Ok。網かけの筆でも欄は変わるが、線の色と地の色は変わらない @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn set_solid_fill_color(state: State<'_>, (brush, color): (GpBrush, Color)) -> Result<Answer, Halt> {
    match held_mut(state.brushes, brush.0)? {
        Ok(Brush::Solid { color: held } | Brush::Hatch { color: held, .. }) => {
            *held = color.0;
            Ok(answer(Status::Ok))
        }
        Ok(Brush::Line(_) | Brush::PathGradient(_) | Brush::Texture(_)) => Err(Halt::Refused(GdiplusCase::AnotherBrush.into())),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipGetBrushType(筆, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は種類の番号 ([`Brush::kind`]) を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn get_brush_type(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell(&mut state, brush.0, out, |brush| Ok(brush.kind()))
}

/// `GdipGetSolidFillColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、グラデーションと絵の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は筆の色の欄 (網かけの筆では、替えるまで 1) を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn get_solid_fill_color(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell(&mut state, brush.0, out, |brush| of_kind(brush.color()))
}

/// `GdipGetHatchStyle(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_solid_fill_color`] と同じ
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの形の番号 (一色の筆では 0) を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn get_hatch_style(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell(&mut state, brush.0, out, |brush| Ok(of_kind(brush.hatch())?.style))
}

/// `GdipGetHatchForegroundColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_solid_fill_color`] と同じ
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの線の色 (一色の筆では不透明な黒) を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn get_hatch_foreground_color(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell(&mut state, brush.0, out, |brush| Ok(of_kind(brush.hatch())?.fore))
}

/// `GdipGetHatchBackgroundColor(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_solid_fill_color`] と同じ
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は網かけの地の色 (一色の筆では不透明な黒) を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_solid_or_hatch_brush_answers_what_it_was_given)
pub fn get_hatch_background_color(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell(&mut state, brush.0, out, |brush| Ok(of_kind(brush.hatch())?.back))
}
