//! 線の書式の値を読む方法 (guest/d2dfact.golden の style.* と、guest/d2dfixed.golden の行)。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::stroke::Stroke;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Figure, Figures, Objects, length};
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::places::Table;

/// 番地 `this` の線の書式。
fn style(objects: &dyn Objects, this: ComObject) -> Result<&Stroke, Halt> {
    let Some(Figure::Stroke(stroke)) = objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    Ok(stroke)
}

/// ID2D1StrokeStyle1::GetStartCap。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 始めの端 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_start_cap(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(style(figures.objects, this)?.start))
}

/// ID2D1StrokeStyle1::GetEndCap。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 終わりの端 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_end_cap(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(style(figures.objects, this)?.end))
}

/// ID2D1StrokeStyle1::GetDashCap。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 点線の端 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_dash_cap(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(style(figures.objects, this)?.dash))
}

/// ID2D1StrokeStyle1::GetLineJoin。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 角 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_line_join(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(style(figures.objects, this)?.join))
}

/// ID2D1StrokeStyle1::GetDashStyle。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 点線の種類 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_dash_style(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(style(figures.objects, this)?.style))
}

/// ID2D1StrokeStyle1::GetStrokeTransformType。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 線の変換の種類の番号 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfixed::the_default_host_matches_windows)
pub fn get_transform_type(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(style(figures.objects, this)?.transform.number()))
}

/// ID2D1StrokeStyle1::GetMiterLimit。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 尖りの限り (ST(0)) @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_miter_limit(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::single(style(figures.objects, this)?.miter.bits()))
}

/// ID2D1StrokeStyle1::GetDashOffset。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 点線のずれ (ST(0)) @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_dash_offset(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::single(style(figures.objects, this)?.offset.bits()))
}

/// ID2D1StrokeStyle1::GetDashesCount。
///
/// # 契約
/// - 拒む: 線の書式でない
/// - 後: 点と間の長さの数 @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_dashes_count(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    length(style(figures.objects, this)?.dashes.len())
}

/// ID2D1StrokeStyle1::GetDashes。
///
/// # 契約
/// - 拒む: 線の書式でないか、個数が 0 でないのに NULL の番地
/// - 後: 個数の欄に点と間の長さを書き、足りない分は 0 を書く @test(sake_d2d1_core::figures::tests::styles_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_dashes(mut figures: Figures<'_>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    let dashes = style(figures.objects, this)?.dashes.clone();
    let mut dashes = dashes.into_iter();
    for at in 0..count.0 {
        let place = Va::new(Table { base: out.get(), stride: 4 }.at(at));
        put(&mut figures.guest, place, &[dashes.next().absent(Absent::PastEnd, 0)])?;
    }
    Ok(Answer::new(0))
}
