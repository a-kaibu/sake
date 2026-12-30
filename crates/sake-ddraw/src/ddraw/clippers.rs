//! クリッパ: 面に付けること、ウィンドウ、切り抜き列。

use sake::win::args::{ComObject, Flags};
use crate::ddraw::cases::DdrawCase;
use super::api::*;
use super::refs::{drop_ref, retain};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::Reply;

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
