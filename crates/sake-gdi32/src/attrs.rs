//! DC の属性とブラシ (gdi32 の `SetBkColor`・`SetBkMode`・`SetTextColor`・`SetBrushOrgEx`・`GetBrushOrgEx`・`MoveToEx`・
//! `GetCurrentPositionEx`・`CreateBrushIndirect`・`UnrealizeObject`, guest/dcstate.golden)。
//!
//! 属性は値を確かめずに覚え、前の値を返す。NULL の DC は ERROR_INVALID_HANDLE で失敗の値を返す。

use sake::win::args::{Hdc, Number};
use crate::cases::Gdi32Case;
use super::deletion::freeing;
use sake_gdi32_core::freeing as freed;
use super::{object, pen};
use sake_gdi32_core::objects;
use sake_gdi32_core::tools::calls as brushes;
use super::Hgdi;
use sake::win::step::Guest;
use sake_kernel32_core::word::Word;
use sake_gdi32_core::dc::{Dcs, Value};
use sake_gdi32_core::dc::calls;
use sake_gdi32_core::dc::small;
use sake_gdi32_core::printing;
use sake_gdi32_core::dc::position::{self, Positions};
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// DC の属性とブラシの関数。
pub static APIS: [Api; 47] = [
    api!(Gdi32, "StartDocA", narrow pure(origin) printing::start_doc),
    api!(Gdi32, "StartDocW", narrow pure(origin) printing::start_doc),
    api!(Gdi32, "SetAbortProc", narrow pure(origin) printing::start_doc),
    api!(Gdi32, "StartPage", narrow pure(origin) printing::page),
    api!(Gdi32, "EndPage", narrow pure(origin) printing::page),
    api!(Gdi32, "EndDoc", narrow pure(origin) printing::page),
    api!(Gdi32, "AbortDoc", narrow pure(origin) printing::page),
    api!(Gdi32, "GdiComment", narrow pure(origin) printing::comment),
    api!(Gdi32, "Escape", narrow pure(origin) printing::escape),
    api!(Gdi32, "ExtEscape", narrow pure(origin) printing::ext_escape),
    api!(Gdi32, "SetDeviceGammaRamp", narrow pure(origin) printing::set_device_gamma_ramp),
    api!(Gdi32, "ColorMatchToTarget", narrow pure(origin) printing::color_match_to_target),
    api!(Gdi32, "ResetDCA", narrow pure(origin) printing::reset_dc),
    api!(Gdi32, "ResetDCW", narrow pure(origin) printing::reset_dc),
    api!(Gdi32, "FixBrushOrgEx", narrow pure(origin) small::fix_brush_org_ex),
    api!(Gdi32, "SetMapperFlags", narrow pure(origin) small::set_mapper_flags),
    api!(Gdi32, "GetAspectRatioFilterEx", narrow pure(origin) small::get_aspect_ratio_filter_ex),
    api!(Gdi32, "CancelDC", narrow pure(origin) small::cancel_dc),
    api!(Gdi32, "UpdateColors", narrow pure(origin) small::update_colors),
    api!(Gdi32, "GetColorAdjustment", narrow pure(origin) small::get_color_adjustment),
    api!(Gdi32, "SetColorAdjustment", narrow pure(origin) small::set_color_adjustment),
    api!(Gdi32, "SetBkColor", pure(dcs) calls::set_bk_color),
    api!(Gdi32, "GetBkColor", pure(dcs) calls::get_bk_color),
    api!(Gdi32, "GetTextColor", pure(dcs) calls::get_text_color),
    api!(Gdi32, "GetBkMode", pure(dcs) calls::get_bk_mode),
    api!(Gdi32, "GetROP2", pure(dcs) calls::get_rop2),
    api!(Gdi32, "GetStretchBltMode", pure(dcs) calls::get_stretch_blt_mode),
    api!(Gdi32, "GetPolyFillMode", pure(dcs) calls::get_poly_fill_mode),
    api!(Gdi32, "SetBkMode", pure(dcs) calls::set_bk_mode),
    api!(Gdi32, "SetStretchBltMode", pure(dcs) calls::set_stretch_blt_mode),
    api!(Gdi32, "SetPolyFillMode", pure(dcs) calls::set_poly_fill_mode),
    api!(Gdi32, "SetROP2", pure(dcs) calls::set_rop2),
    api!(Gdi32, "SetTextColor", pure(dcs) calls::set_text_color),
    api!(Gdi32, "SetBrushOrgEx", pure(origin) calls::set_brush_org_ex),
    api!(Gdi32, "GetBrushOrgEx", pure(origin) calls::get_brush_org_ex),
    api!(Gdi32, "MoveToEx", pure(positions) position::move_to_ex),
    api!(Gdi32, "GetCurrentPositionEx", narrow pure(positions) position::get_current_position_ex),
    api!(Gdi32, "CreateBrushIndirect", pure(pen::making) brushes::create_brush_indirect),
    api!(Gdi32, "UnrealizeObject", pure(object::table) objects::unrealize_object),
    api!(Gdi32, "SetTextAlign", pure(dcs) calls::set_text_align),
    api!(Gdi32, "GetTextAlign", pure(dcs) calls::get_text_align),
    api!(Gdi32, "SetTextCharacterExtra", pure(dcs) calls::set_text_character_extra),
    api!(Gdi32, "GetTextCharacterExtra", pure(dcs) calls::get_text_character_extra),
    api!(Gdi32, "SetArcDirection", pure(arcs) calls::set_arc_direction),
    api!(Gdi32, "SaveDC", pure(freeing) freed::save_dc),
    api!(Gdi32, "RestoreDC", step(freeing) freed::Freeing<freed::RestoreDc>),
    api!(Gdi32, "GetArcDirection", pure(dcs) calls::get_arc_direction),
];


/// ブラシの原点の関数の借りる状態。
fn origin<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> calls::Origin<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    calls::Origin { dcs: gdi, guest: Guest::new(env, process) }
}

/// 円弧の向きを置く関数の借りる状態。
fn arcs<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> calls::Arcs<'a> {
    let width = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    calls::Arcs { dcs: ctx.dll_mut(), width }
}

/// DC の属性の関数の借りる状態。
pub(super) fn dcs<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn Dcs {
    ctx.dll_mut()
}

/// DC `dc` の伸縮の形を `mode` にする (他の DLL の描画の準備。表の SetStretchBltMode と同じ規則)。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE、他は伸縮の形が `mode` @test(sake::guests drawdib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Hdc, Number) -> Result<(), End>)]
pub fn set_stretch_mode(ctx: &mut Ctx<'_, '_, Gdi>, dc: Hdc, mode: Number) -> Result<(), End> {
    if dc.0 == 0 {
        ctx.set_last_error(WinError::INVALID_HANDLE)?;
        return Ok(());
    }
    let attributes = ctx.dll_mut().attributes_mut(dc).ok_or(unsupported("SetStretchBltMode", Gdi32Case::NotDc))?;
    attributes.replace(Value::Stretch, mode.0);
    Ok(())
}


/// ペンの位置の関数の借りる状態。
fn positions<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Positions<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Positions { dcs: gdi, guest: Guest::new(env, process) }
}

impl position::Pens for Gdi {
    fn recording(&mut self, dc: Hgdi) -> Option<&mut crate::metafile::Recording> {
        crate::metafile::recording_mut(self, dc.0)
    }

    fn state_mut(&mut self, dc: Hgdi) -> Option<&mut super::DcState> {
        self.dc_state_mut(dc)
    }
}
