//! DC の属性とブラシ (gdi32 の `SetBkColor`・`SetBkMode`・`SetTextColor`・`SetBrushOrgEx`・`GetBrushOrgEx`・`MoveToEx`・
//! `GetCurrentPositionEx`・`CreateBrushIndirect`・`UnrealizeObject`, guest/dcstate.golden)。
//!
//! 属性は値を確かめずに覚え、前の値を返す。NULL の DC は ERROR_INVALID_HANDLE で失敗の値を返す。

use sake::win::args::{Coord, Hdc, Number, RecordableDc};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use super::api::{dc_ref_of, solid_brush};
use super::{Hgdi, Object};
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
    api!(Gdi32, "CreateBrushIndirect", create_brush_indirect),
    api!(Gdi32, "UnrealizeObject", unrealize_object),
    api!(Gdi32, "SetTextAlign", pure(dcs) calls::set_text_align),
    api!(Gdi32, "GetTextAlign", pure(dcs) calls::get_text_align),
    api!(Gdi32, "SetTextCharacterExtra", pure(dcs) calls::set_text_character_extra),
    api!(Gdi32, "GetTextCharacterExtra", pure(dcs) calls::get_text_character_extra),
    api!(Gdi32, "SetArcDirection", pure(arcs) calls::set_arc_direction),
    api!(Gdi32, "SaveDC", portable save_dc),
    api!(Gdi32, "RestoreDC", portable restore_dc),
    api!(Gdi32, "GetArcDirection", pure(dcs) calls::get_arc_direction),
];

/// BS_SOLID・BS_NULL。
const BS_SOLID: u32 = 0;
const BS_NULL: u32 = 1;
/// NULL_BRUSH の番号。
const NULL_BRUSH: u32 = 5;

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
    let [x0, y0] = dc_ref_of(ctx.dll(), api, dc)?.place.logical();
    if old != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(old), &point_bytes(Point { x: x0, y: y0 }))?
    {
        return Ok(reply);
    }
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    current.place.reach([x.cast_signed(), y.cast_signed()]);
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
    let [x, y] = dc_ref_of(ctx.dll(), api, dc)?.place.logical();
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
        current.place.ask();
    }
    get_position(ctx, "GetCurrentPositionEx", [dc.0, out.get()])
}

/// # 契約
/// - 拒む: BS_SOLID と BS_NULL 以外の形なら `Unsupported`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: BS_SOLID はその COLORREF (上の 8 ビットも) の単色のブラシ (ハッチは覚えない) を作ってハンドルを返す。BS_NULL は標準の NULL_BRUSH のハンドル。最後のエラーは変えない。LOGBRUSH を読めなければアクセス違反 @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_brush_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (brush,): (Va,)) -> Result<Reply, End> {
    const API: &str = "CreateBrushIndirect";
    let [style, color, _] = match ctx.read_or_raise::<[u32; 3]>(brush)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    match style {
        BS_SOLID => solid_brush(ctx, color),
        BS_NULL => Ok(Reply::Return(ctx.dll().stock(NULL_BRUSH).ok_or(state("標準の NULL_BRUSH"))?.0)),
        _ => Err(unsupported(API, Gdi32Case::OtherBrushStyle)),
    }
}

/// # 契約
/// - 拒む: NULL でもブラシでもペンでもないハンドルなら `Unsupported`
/// - 後: ブラシ (標準のものも) は TRUE、NULL とペンは FALSE。どれも最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hgdi,)) -> Result<Reply, End>)]
fn unrealize_object(ctx: &mut Ctx<'_, '_, Gdi>, (object,): (Hgdi,)) -> Result<Reply, End> {
    if object.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    match ctx.dll().get(Hgdi(object.0)) {
        Some(Object::Brush(_)) => Ok(Reply::Return(TRUE)),
        Some(Object::Pen(..)) => Ok(Reply::Return(FALSE)),
        Some(Object::Bitmap(..) | Object::Palette(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Dc(_) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => Err(unsupported("UnrealizeObject", Gdi32Case::NotBrushOrPen)),
    }
}

/// GDI の SaveDC: DC の状態 (面と選んだオブジェクト・clip・属性、全部) をその DC の積み場に写して積み、深さ (1 始まり) を返す。
///
/// 実機で測った規則 (guest/gditext.golden): 最初は 1、続けて積むと 2。NULL の DC は 0。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: DC なら状態を積んで深さを返す。NULL と DeleteDC で消した DC は 0。最後のエラーは変えない @test(sake::guests gdirandom::the_default_host_matches_windows) @test(sake::guests gditext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — なし (unsupported は変えない)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn save_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "SaveDC";
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    if ctx.dll().is_dead_dc(Hgdi(dc.0)) {
        return Ok(Reply::Return(0));
    }
    let depth = ctx.dll_mut().save_dc(Hgdi(dc.0)).ok_or(unsupported(API, Gdi32Case::NotDc))?;
    Ok(Reply::Return(depth))
}

/// GDI の RestoreDC: 積んだ状態に戻す。負の数は今の深さからさかのぼる数、正の数は絶対の深さ。
/// 戻すと、戻した深さとその上は捨てる (だから全部戻すと次の SaveDC はまた 1)。
///
/// 実機で測った規則 (guest/gditext.golden): -1 で一つ戻る。絶対の深さ 1 で最初に戻る。
/// 無い深さ (99) と 0 は FALSE。NULL の DC は FALSE。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: DC で戻す先があれば状態を戻して TRUE。NULL と DeleteDC で消した DC、無い深さ、0 なら FALSE。最後のエラーは変えない @test(sake::guests gdirandom::the_default_host_matches_windows) @test(sake::guests gditext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — なし (unsupported は変えない)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
fn restore_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc, level): (Hdc, Number)) -> Result<Reply, End> {
    const API: &str = "RestoreDC";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if ctx.dll().is_dead_dc(Hgdi(dc.0)) {
        return Ok(Reply::Return(FALSE));
    }
    let level = i32::from_le_bytes(level.0.to_le_bytes());
    let restored = ctx.dll_mut().restore_dc(Hgdi(dc.0), level).ok_or(unsupported(API, Gdi32Case::NotDc))?;
    super::api::release_orphans(ctx)?;
    Ok(Reply::Return(if restored { TRUE } else { FALSE }))
}
