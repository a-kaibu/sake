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
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, caps, paths) = gdiplus.objects.cap_shelf();
    calls::State { running, made, caps, paths, guest: Guest::new(env, process) }
}

/// 線の端の関数。
pub static APIS: [Api; 23] = [
    api!(Gdiplus, "GdipCloneCustomLineCap", narrow pure(caps) calls::clone_custom_line_cap),
    api!(Gdiplus, "GdipCreateAdjustableArrowCap", narrow pure(caps) calls::create_adjustable_arrow_cap),
    api!(Gdiplus, "GdipCreateCustomLineCap", narrow pure(caps) calls::create_custom_line_cap),
    api!(Gdiplus, "GdipDeleteCustomLineCap", narrow pure(caps) calls::delete_custom_line_cap),
    api!(Gdiplus, "GdipGetAdjustableArrowCapFillState", narrow pure(caps) calls::get_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipGetAdjustableArrowCapHeight", narrow pure(caps) calls::get_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipGetAdjustableArrowCapMiddleInset", narrow pure(caps) calls::get_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipGetAdjustableArrowCapWidth", narrow pure(caps) calls::get_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipGetCustomLineCapBaseCap", narrow pure(caps) calls::get_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipGetCustomLineCapBaseInset", narrow pure(caps) calls::get_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeCaps", narrow pure(caps) calls::get_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeJoin", narrow pure(caps) calls::get_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipGetCustomLineCapType", narrow pure(caps) calls::get_custom_line_cap_type),
    api!(Gdiplus, "GdipGetCustomLineCapWidthScale", narrow pure(caps) calls::get_custom_line_cap_width_scale),
    api!(Gdiplus, "GdipSetAdjustableArrowCapFillState", narrow pure(caps) calls::set_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipSetAdjustableArrowCapHeight", narrow pure(caps) calls::set_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipSetAdjustableArrowCapMiddleInset", narrow pure(caps) calls::set_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipSetAdjustableArrowCapWidth", narrow pure(caps) calls::set_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipSetCustomLineCapBaseCap", narrow pure(caps) calls::set_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipSetCustomLineCapBaseInset", narrow pure(caps) calls::set_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeCaps", narrow pure(caps) calls::set_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeJoin", narrow pure(caps) calls::set_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipSetCustomLineCapWidthScale", narrow pure(caps) calls::set_custom_line_cap_width_scale),
];
