//! GDI+ の線の端 (GpCustomLineCap と GpAdjustableArrowCap) の 23 個の関数。
//!
//! 道から作れるかと矢じりの形の規則は [`rules`] にある。どの関数も最後のエラーを変えない (guest/gdipcap.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Bool32, EnumNumber, GpCap, GpPath};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use crate::objects;
use crate::path::Path;
use sake_vector::real::Real;
use crate::status::{Answer, Status};

pub(crate) use sake_gdiplus_rules::cap::Cap;
use sake_gdiplus_rules::cap::{Arrow, LineCap, Part, fits};

mod arrow;
mod custom;

use arrow::{get_adjustable_arrow_cap_height, set_adjustable_arrow_cap_height, get_adjustable_arrow_cap_width, set_adjustable_arrow_cap_width, get_adjustable_arrow_cap_middle_inset, set_adjustable_arrow_cap_middle_inset, get_adjustable_arrow_cap_fill_state, set_adjustable_arrow_cap_fill_state};
use custom::{create_custom_line_cap, create_adjustable_arrow_cap, clone_custom_line_cap, delete_custom_line_cap, get_custom_line_cap_type, get_custom_line_cap_base_cap, get_custom_line_cap_base_inset, get_custom_line_cap_width_scale, get_custom_line_cap_stroke_join, get_custom_line_cap_stroke_caps, set_custom_line_cap_base_cap, set_custom_line_cap_stroke_caps, set_custom_line_cap_base_inset, set_custom_line_cap_width_scale, set_custom_line_cap_stroke_join};

/// 線の端の関数。
pub static APIS: [Api; 23] = [
    api!(Gdiplus, "GdipCloneCustomLineCap", clone_custom_line_cap),
    api!(Gdiplus, "GdipCreateAdjustableArrowCap", create_adjustable_arrow_cap),
    api!(Gdiplus, "GdipCreateCustomLineCap", create_custom_line_cap),
    api!(Gdiplus, "GdipDeleteCustomLineCap", delete_custom_line_cap),
    api!(Gdiplus, "GdipGetAdjustableArrowCapFillState", get_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipGetAdjustableArrowCapHeight", get_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipGetAdjustableArrowCapMiddleInset", get_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipGetAdjustableArrowCapWidth", get_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipGetCustomLineCapBaseCap", get_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipGetCustomLineCapBaseInset", get_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeCaps", get_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeJoin", get_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipGetCustomLineCapType", get_custom_line_cap_type),
    api!(Gdiplus, "GdipGetCustomLineCapWidthScale", get_custom_line_cap_width_scale),
    api!(Gdiplus, "GdipSetAdjustableArrowCapFillState", set_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipSetAdjustableArrowCapHeight", set_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipSetAdjustableArrowCapMiddleInset", set_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipSetAdjustableArrowCapWidth", set_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipSetCustomLineCapBaseCap", set_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipSetCustomLineCapBaseInset", set_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeCaps", set_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeJoin", set_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipSetCustomLineCapWidthScale", set_custom_line_cap_width_scale),
];

/// ポインタ `handle` の道。NULL は点の無い道とする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: NULL なら点の無い道 (点の無い道を渡すのと同じ答えになる)、他はその道 @test(sake::guests gdipcap::the_default_host_matches_windows)
fn path_or_none(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Path, End> {
    if handle == 0 {
        return Ok(Path::default());
    }
    match objects::held_object::<Path>(ctx, api, handle)? {
        Ok(path) => Ok(path),
        Err(_) => Err(unsupported(api, GdiplusCase::UnknownObject)),
    }
}

/// ポインタ `handle` の矢じりの一つの値を `part` にする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: NULL なら InvalidParameter、今の値と等しければ何も変えずに Ok、他は [`Cap::reshape`] で作り直して Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, Part) -> Result<Reply, End>)]
fn reshape(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, part: Part) -> Result<Reply, End> {
    match objects::held_mut::<Cap>(ctx, api, handle)? {
        Ok(cap) => {
            let Some(arrow) = cap.shape.arrow() else { return Err(unsupported(api, GdiplusCase::NotAnArrow)) };
            if let Some(arrow) = arrow.with(part) {
                cap.reshape(arrow);
            }
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// ポインタ `handle` の端の、`place` の指す値を `value` にする。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は値を確かめずに替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, u32, T, fn(&mut Cap) -> &mut T) -> Result<Reply, End>)]
fn store<T>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, value: T, place: fn(&mut Cap) -> &mut T) -> Result<Reply, End> {
    match objects::held_mut::<Cap>(ctx, api, handle)? {
        Ok(cap) => {
            *place(cap) = value;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

