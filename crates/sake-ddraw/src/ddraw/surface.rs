//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

mod overlay;
pub(super) use overlay::{initialize_surface, set_surface_desc, blt_batch, add_overlay_dirty_rect, get_overlay_position, set_overlay_position, enum_overlay_z_orders, update_overlay, update_overlay_display, update_overlay_z_order};

use sake_raster::geom::Size;
use sake::win::args::{ComObject, Coord, DataLength, Flags, Param};
use crate::ddraw::cases::DdrawCase;
use sake::win::handles::Handle as KernelHandle;
use super::api::*;
pub(super) use sake_ddraw_core::surface::describe;
use sake_ddraw_core::borrow::Surfaces;
use sake_winapi::guest::Guest;
use super::refs::lend;
use sake_raster::surface::plane::{Format, Plane};
use super::{Backing, DDSCAPS_VIDEOMEMORY, Surface};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::Va;
use sake::win::api::unsupported;

use sake::win::{Reply, state};

/// 面の関数が借りるもの。
pub(super) fn surfaces<'a>(ctx: &'a mut Ctx<'_, '_, Ddraw>) -> Surfaces<'a> {
    let process = ctx.process();
    let (ddraw, _, _, env) = ctx.layers();
    Surfaces { table: &mut ddraw.table, guest: Guest::new(env, process) }
}

/// 画面の並び (実機: 1024×768 なら行の幅 4096)。
pub(super) fn screen(size: (i32, i32)) -> Result<Plane, End> {
    let width = u32::try_from(size.0).map_err(|_| state("画面の幅"))?;
    let height = u32::try_from(size.1).map_err(|_| state("画面の高さ"))?;
    Plane::surface(Size { width, height }, Format::Rgb32).ok_or(state("画面の大きさ"))
}

/// オフスクリーン面の画素の番地。
pub(super) fn pixels_of(surface: &Surface, api: &'static str) -> Result<u32, End> {
    match surface.backing {
        Some(Backing { pixels, reserved: _ }) => Ok(pixels),
        None => Err(unsupported(api, DdrawCase::PrimaryDirectAccess)),
    }
}

/// `flags` が 1 なら DD_OK (画面は進まないので待つことがない)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, KernelHandle)) -> Result<Reply, End>)]
pub(super) fn wait_for_vertical_blank(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, _event): (ComObject, Flags, KernelHandle)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::WaitForVerticalBlank";
    device(ctx.dll(), API, this.0)?;
    // 実機: 0 と 8 は DDERR_INVALIDPARAMS、1 (BLOCKBEGIN) は DD_OK、2 (BLOCKEND) は E_NOTIMPL (ddflip.golden)。
    Ok(Reply::Return(match flags.0 {
        1 => DD_OK,
        2 => 0x8000_4001,
        _ => DDERR_INVALIDPARAMS,
    }))
}


pub(super) use sake_ddraw_core::codes::E_FAIL;



pub(super) const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;



/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面を作った DirectDraw のインターフェイスに参照を一つ足して書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_dd_interface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetDDInterface";
    let maker = surface(ctx.dll(), API, this.0)?.owner.face;
    lend(ctx, API, out.get(), maker)?;
    Ok(Reply::Return(DD_OK))
}
