//! DC の属性とブラシ (gdi32 の `SetBkColor`・`SetBkMode`・`SetTextColor`・`SetBrushOrgEx`・`GetBrushOrgEx`・`MoveToEx`・
//! `GetCurrentPositionEx`・`CreateBrushIndirect`・`UnrealizeObject`, guest/dcstate.golden)。
//!
//! 属性は値を確かめずに覚え、前の値を返す。NULL の DC は ERROR_INVALID_HANDLE で失敗の値を返す。

use sake::win::args::{Coord, Hdc, Number, RecordableDc};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use super::api::dc_ref_of;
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
pub(crate) use sake_gdi32_core::dc::calls::point_bytes;
use sake_geom::Point;
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake::win::ctx::Ctx;
use crate::Gdi;

/// DC の属性とブラシの関数。
pub static APIS: [Api; 26] = [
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
    api!(Gdi32, "MoveToEx", portable move_to_ex),
    api!(Gdi32, "GetCurrentPositionEx", get_current_position_ex),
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

/// ペンの位置を (`x`, `y`) にし、`old` が NULL でなければ前の位置を書く。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は前の位置を `old` へ書いて (書けなければアクセス違反で何も変えない) 位置を替えて TRUE。最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 順序: 前の位置を書いてから替える
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 4]) -> Result<Reply, End>)]
fn set_position(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let [x0, y0] = dc_ref_of(ctx.dll(), api, dc)?.place().logical();
    if old != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(old), &point_bytes(Point { x: x0, y: y0 }))?
    {
        return Ok(reply);
    }
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    current.reach([x.cast_signed(), y.cast_signed()]);
    current.path.lift();
    current.pen.restart();
    Ok(Reply::Return(TRUE))
}

/// ペンの位置を `out` へ書く。
///
/// # 契約
/// - 拒む: DC でないハンドル、NULL の出力先なら `Unsupported`
/// - 後: 位置を `out` へ書いて TRUE (書けなければアクセス違反)。最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 2]) -> Result<Reply, End>)]
fn get_position(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, out]: [u32; 2]) -> Result<Reply, End> {
    let [x, y] = dc_ref_of(ctx.dll(), api, dc)?.place().logical();
    if out == 0 {
        return Err(unsupported(api, Gdi32Case::NullOut));
    }
    Ok(Reply::after(ctx.write_or_raise(Va::new(out), &point_bytes(Point { x, y }))?, Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: `set_position` の拒むもの
/// - 後: ペンの位置を替える (`set_position`) @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `set_position` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (RecordableDc, Coord, Coord, Va)) -> Result<Reply, End>)]
fn move_to_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, old): (RecordableDc, Coord, Coord, Va)) -> Result<Reply, End> {
    if crate::metafile::is_recording(ctx.dll(), dc.0) {
        return crate::metafile::move_to(ctx, dc.0, sake_geom::Point { x: x.0, y: y.0 }, old);
    }
    set_position(ctx, "MoveToEx", [dc.0, x.0.cast_unsigned(), y.0.cast_unsigned(), old.get()])
}

/// # 契約
/// - 拒む: `get_position` の拒むもの
/// - 後: ペンの位置を書く (`get_position`) @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `get_position` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (RecordableDc, Va)) -> Result<Reply, End>)]
fn get_current_position_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (RecordableDc, Va)) -> Result<Reply, End> {
    if crate::metafile::is_recording(ctx.dll(), dc.0) {
        return crate::metafile::current_position(ctx, dc.0, out);
    }
    if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)) {
        current.ask_position();
    }
    get_position(ctx, "GetCurrentPositionEx", [dc.0, out.get()])
}
