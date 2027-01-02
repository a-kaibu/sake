//! GDI+ の線の端 (GpCustomLineCap と GpAdjustableArrowCap) の 23 個の関数。
//!
//! 処理は [`sake_gdiplus_core::cap::calls`] にある。ここは表の行と、実行の文脈から状態を借りる関数だけを持つ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::cap::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::cap::Cap;

/// 線の端の関数が借りる状態。
fn caps<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let arithmetic = crate::arithmetic(ctx);
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, caps, paths) = gdiplus.objects.cap_shelf();
    calls::State { running, made, caps, paths, arithmetic, guest: Guest::new(env, process) }
}

/// 線の端の関数。
pub static APIS: [Api; 23] = [
    api!(Gdiplus, "GdipCloneCustomLineCap", pure(caps) calls::clone_custom_line_cap),
    api!(Gdiplus, "GdipCreateAdjustableArrowCap", pure(caps) calls::create_adjustable_arrow_cap),
    api!(Gdiplus, "GdipCreateCustomLineCap", pure(caps) calls::create_custom_line_cap),
    api!(Gdiplus, "GdipDeleteCustomLineCap", pure(caps) calls::delete_custom_line_cap),
    api!(Gdiplus, "GdipGetAdjustableArrowCapFillState", pure(caps) calls::get_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipGetAdjustableArrowCapHeight", pure(caps) calls::get_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipGetAdjustableArrowCapMiddleInset", pure(caps) calls::get_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipGetAdjustableArrowCapWidth", pure(caps) calls::get_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipGetCustomLineCapBaseCap", pure(caps) calls::get_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipGetCustomLineCapBaseInset", pure(caps) calls::get_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeCaps", pure(caps) calls::get_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeJoin", pure(caps) calls::get_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipGetCustomLineCapType", pure(caps) calls::get_custom_line_cap_type),
    api!(Gdiplus, "GdipGetCustomLineCapWidthScale", pure(caps) calls::get_custom_line_cap_width_scale),
    api!(Gdiplus, "GdipSetAdjustableArrowCapFillState", pure(caps) calls::set_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipSetAdjustableArrowCapHeight", pure(caps) calls::set_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipSetAdjustableArrowCapMiddleInset", pure(caps) calls::set_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipSetAdjustableArrowCapWidth", pure(caps) calls::set_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipSetCustomLineCapBaseCap", pure(caps) calls::set_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipSetCustomLineCapBaseInset", pure(caps) calls::set_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeCaps", pure(caps) calls::set_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeJoin", pure(caps) calls::set_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipSetCustomLineCapWidthScale", pure(caps) calls::set_custom_line_cap_width_scale),
];
