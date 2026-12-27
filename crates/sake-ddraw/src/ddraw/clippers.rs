//! クリッパ: 面に付けること、ウィンドウ、切り抜き列。

use sake_ddraw_core::sizes::{self};
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{ComObject, Flags};
use crate::ddraw::cases::DdrawCase;
use super::api::*;
use super::refs::{drop_ref, lend, retain};
use sake_raster::surface::plane::Rect;
use super::{ClipList, Kind};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::ole32::com::{IID_IUNKNOWN, guid};
use sake::win::args::Hwnd;
use sake::win::{Reply, state};

const E_NOINTERFACE: u32 = 0x8000_4002;

/// IDirectDrawClipper の IID。
const IID_CLIPPER: [u8; 16] = guid(0x6C14DB85_A733_11CE_A521_0020AF0BE560);

/// クリッパを付け (参照を一つ増やし) て DD_OK。NULL なら外す。外れた前のクリッパの参照は一つ減る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, clipper): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::SetClipper";
    surface(ctx.dll(), API, this.0)?;
    // 実機: オフスクリーン面にも付けられる。NULL は外し、付け直しもできる (ddclip.golden)。
    if clipper.0 != 0 {
        clipper_mut(ctx.dll_mut(), API, clipper.0)?;
    }
    let previous = surface(ctx.dll(), API, this.0)?.clipper;
    if clipper.0 != 0 {
        retain(ctx, API, clipper.0)?;
    }
    if let Some(previous) = previous {
        drop_ref(ctx, previous)?;
    }
    surface_mut(ctx.dll_mut(), API, this.0)?.clipper = if clipper.0 == 0 { None } else { Some(clipper.0) };
    Ok(Reply::Return(DD_OK))
}

/// クリッパのウィンドウ (決めていなければ NULL) を書いて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_hwnd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetHWnd";
    // 実機: ウィンドウを決めていなければ NULL を書いて DD_OK。
    let hwnd = clipper_mut(ctx.dll_mut(), API, this.0)?.hwnd.map(|hwnd| hwnd.0).absent(Absent::Unset, 0);
    write_out(ctx, API, out.get(), &hwnd.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// クリッパのウィンドウをそれにして DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Hwnd)) -> Result<Reply, End>)]
pub(super) fn set_hwnd(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, hwnd): (ComObject, Flags, Hwnd)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetHWnd";
    if not_initialized(ctx.dll(), this.0) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    // 実機: NULL を渡すと、ウィンドウを外して DD_OK (ddcom.golden)。
    if flags.0 != 0 || (hwnd.0 != 0 && super::needs::window_of(ctx, Hwnd(hwnd.0)).is_none()) {
        return Err(unsupported(API, DdrawCase::OtherFlagsOrNotWindow));
    }
    clipper_mut(ctx.dll_mut(), API, this.0)?.hwnd = (hwnd.0 != 0).then_some(Hwnd(hwnd.0));
    Ok(Reply::Return(DD_OK))
}

/// クリッパの矩形をリストのものにして DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn set_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, list, flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::SetClipList";
    if flags.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlags));
    }
    // 実機: NULL のリストは DD_OK (ddobj.golden の clip-setlist) — リストを外す。
    if list.get() == 0 {
        clipper_mut(ctx.dll_mut(), API, this.0)?.list = None;
        return Ok(Reply::Return(DD_OK));
    }
    let size = read_word(ctx, API, list.get())?;
    let kind = read_word(ctx, API, list.get().checked_add(4).ok_or(state("リストの番地"))?)?;
    let count = read_word(ctx, API, list.get().checked_add(8).ok_or(state("リストの番地"))?)?;
    if size != 32 || kind != 1 {
        return Err(unsupported(API, DdrawCase::RegionDataWrongHeaderOrType));
    }
    // RGNDATAHEADER の rcBound と、続く矩形の列。
    let length = sizes::region(count).ok_or(state("リストの大きさ"))?;
    let bytes = read_in(ctx, API, list.get(), length)?;
    // 頭の 16 バイトは読んだ語で、rcBound はその後。
    let (bound, rects) = bytes.as_chunks::<16>().0.get(1..).and_then(<[[u8; 16]]>::split_first).ok_or(state("リストの頭"))?;
    let rects = rects.iter().map(|rect| Rect::from_bytes(*rect)).collect();
    clipper_mut(ctx.dll_mut(), API, this.0)?.list = Some(ClipList { bound: Rect::from_bytes(*bound), rects });
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでない、読めない IID か書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。IDirectDrawClipper か IUnknown なら参照を増やして自らを返し DD_OK、
///   他は E_NOINTERFACE @test(sake::guests ddobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::QueryInterface";
    clipper_mut(ctx.dll_mut(), API, this.0)?;
    // 実機: NULL の出力先は E_INVALIDARG (ddobj.golden の clip-qi-null)。
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, iid.get(), 16)?;
    if wanted != IID_CLIPPER && wanted != IID_IUNKNOWN {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    lend(ctx, API, out.get(), this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: クリッパでなければ `End`
/// - 後: 作ってあるクリッパなので DDERR_ALREADYINITIALIZED (0x88760005) @test(sake::guests ddobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn initialize_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _dd, _flags): (ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::Initialize";
    if let Kind::Clipper(clipper) = kind_mut(ctx.dll_mut(), API, this.0)?
        && clipper.pending
    {
        clipper.pending = false;
        return Ok(Reply::Return(DD_OK));
    }
    clipper_mut(ctx.dll_mut(), API, this.0)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の clip-init-null/dd)。
    Ok(Reply::Return(0x8876_0005))
}

/// # 契約
/// - 拒む: クリッパでない、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG。1 を書いて DD_OK (実機: リストの無い新しいクリッパでも 1 — ddobj.golden) @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書くために借りる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn is_clip_list_changed(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::IsClipListChanged";
    clipper_mut(ctx.dll_mut(), API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_out(ctx, API, out.get(), &1u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 出力が NULL なら大きさを、そうでなければ RGNDATA を書いて DD_OK。全体を囲む矩形も矩形も決めたとおり (実機: ddclip.golden の list)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_clip_list(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _rect, out, size): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawClipper::GetClipList";
    let Some(ClipList { bound, rects }) = clipper_mut(ctx.dll_mut(), API, this.0)?.list.clone() else {
        return Ok(Reply::Return(DDERR_NOCLIPLIST));
    };
    let count = u32::try_from(rects.len()).map_err(|_| state("矩形の数"))?;
    let needed = sizes::region(count).ok_or(state("リストの大きさ"))?;
    if out.get() == 0 {
        write_out(ctx, API, size.get(), &needed.to_le_bytes())?;
        return Ok(Reply::Return(DD_OK));
    }
    let header = sizes::region_header(count).ok_or(state("矩形の大きさ"))?;
    let mut bytes = sake::guest::le_bytes(header.as_slice());
    for rect in std::iter::once(&bound).chain(&rects) {
        bytes.extend_from_slice(&rect.bytes());
    }
    write_out(ctx, API, out.get(), &bytes)?;
    write_out(ctx, API, size.get(), &needed.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか書けない出力先なら `End`。クリッパを付けていなければ DDERR_NOCLIPPERATTACHED
/// - 後: 付けたクリッパの番地を書き、参照を一つ増やして DD_OK @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書く途中か、書いた後で参照を増やせずに止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetClipper";
    let Some(clipper) = surface(ctx.dll(), API, this.0)?.clipper else {
        return Ok(Reply::Return(DDERR_NOCLIPPERATTACHED));
    };
    lend(ctx, API, out.get(), clipper)?;
    Ok(Reply::Return(DD_OK))
}
