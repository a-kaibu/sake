//! 矢印の線の端の関数。

use super::*;

/// `GdipGetAdjustableArrowCapHeight(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は高さを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_adjustable_arrow_cap_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapHeight";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.height.bits()).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapHeight(端, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の高さと等しければ何も変えず (底の端と底の引っ込みも)、他は高さを替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
pub(super) fn set_adjustable_arrow_cap_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, height): (GpCap, Real)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapHeight", cap.0, Part::Height(height))
}

/// `GdipGetAdjustableArrowCapWidth(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は幅を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_adjustable_arrow_cap_width(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapWidth";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.width.bits()).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapWidth(端, 幅)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の幅と等しければ何も変えず (底の端と底の引っ込みも)、他は幅を替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
pub(super) fn set_adjustable_arrow_cap_width(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, width): (GpCap, Real)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapWidth", cap.0, Part::Width(width))
}

/// `GdipGetAdjustableArrowCapMiddleInset(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は中の切れ込みを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_adjustable_arrow_cap_middle_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapMiddleInset";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.middle.bits()).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapMiddleInset(端, 中の切れ込み)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の中の切れ込みと等しければ何も変えず (底の端と底の引っ込みも)、他は中の切れ込みを替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
pub(super) fn set_adjustable_arrow_cap_middle_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, middle): (GpCap, Real)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapMiddleInset", cap.0, Part::Middle(middle))
}

/// `GdipGetAdjustableArrowCapFillState(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は塗るかの値 (渡した 32 ビットのまま)を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_adjustable_arrow_cap_fill_state(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapFillState";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.filled).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapFillState(端, 塗るか)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の塗るかと等しければ何も変えず (底の端と底の引っ込みも)、他は塗るかを替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_adjustable_arrow_cap_fill_state(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, filled): (GpCap, Bool32)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapFillState", cap.0, Part::Filled(filled.0))
}
