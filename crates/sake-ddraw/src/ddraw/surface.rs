//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

mod data;
mod overlay;
pub(super) use data::{change_uniqueness_value, get_uniqueness_value, get_lod, set_lod, get_priority, set_priority, set_private_data, get_private_data, free_private_data};
pub(super) use overlay::{initialize_surface, set_surface_desc, blt_batch, add_overlay_dirty_rect, get_overlay_position, set_overlay_position, enum_overlay_z_orders, update_overlay, update_overlay_display, update_overlay_z_order};

use sake_raster::geom::Size;
use sake::win::args::{ComObject, Coord, DataLength, Flags, Number, Param};
use crate::ddraw::cases::DdrawCase;
use sake::win::handles::Handle as KernelHandle;
use super::api::*;
pub(super) use sake_ddraw_core::surface::describe;
use super::refs::{lend, surface_version};
use sake_raster::surface::plane::{Format, Plane};
use super::desc::{Caps2, Layout};
use super::{Backing, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, Surface};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::Va;
use sake::win::api::unsupported;

use sake::win::{Reply, state};

/// 画面の並び (実機: 1024×768 なら行の幅 4096)。
pub(super) fn screen(size: (i32, i32)) -> Result<Plane, End> {
    let width = u32::try_from(size.0).map_err(|_| state("画面の幅"))?;
    let height = u32::try_from(size.1).map_err(|_| state("画面の高さ"))?;
    Plane::surface(Size { width, height }, Format::Rgb32).ok_or(state("画面の大きさ"))
}

/// # 契約
/// - 拒む: 面でないか、読み書きできない記述なら `End`
/// - 後: dwSize が呼んだ版の記述の大きさでなければ何も書かず E_INVALIDARG。ほかは画素の番地を 0 にした面の記述を書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetSurfaceDesc";
    let form = surface_version(ctx.dll(), API, this.0)?.form();
    if read_word(ctx, API, desc.get())? != form.size() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = describe(surface(ctx.dll(), API, this.0)?, 0, form).bytes_of(form);
    write_out(ctx, API, desc.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// 面は失われないので DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn is_lost(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    surface(ctx.dll(), "IDirectDrawSurface7::IsLost", this.0)?;
    // 表示の形式を変えないので、面は失われない (実機: 主面・システムメモリ・ビデオメモリの面で 0)。
    Ok(Reply::Return(DD_OK))
}

/// 何もせず DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn restore(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    surface(ctx.dll(), "IDirectDrawSurface7::Restore", this.0)?;
    Ok(Reply::Return(DD_OK))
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


pub(super) const E_FAIL: u32 = 0x8000_4005;



pub(super) const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;



/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面の画素の形式を DDPIXELFORMAT に書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_format(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetPixelFormat";
    // 実機: 32 ビットの面の旗は DDPF_RGB だけ (ddsurfq.golden)。
    let described = surface(ctx.dll(), API, this.0)?.described;
    write_out(ctx, API, out.get(), &described.bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: GetSurfaceDesc と同じ性質 (種類・場所・連鎖の位置) を、呼んだ版の DDSCAPS2 (16 バイト) か DDSCAPS (4 バイト) で書いて DD_OK @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn surface_get_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetCaps";
    let words = surface_version(ctx.dll(), API, this.0)?.caps_words();
    let Caps2 { caps, caps2, caps3, caps4 } = surface(ctx.dll(), API, this.0)?.caps;
    let bytes: Vec<u8> = sake::guest::le_bytes([caps, caps2, caps3, caps4].get(..words).ok_or(state("GetCaps の語の数"))?);
    write_out(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 1 (DDBLT WAIT) か 2 なら DD_OK、0 なら E_INVALIDARG @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn get_blt_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::GetBltStatus";
    surface(ctx.dll(), API, this.0)?;
    // 転送は全部同期なので終わっている。実機: flags 0 は E_INVALIDARG (ddsurfq.golden の bltstat0)。
    Ok(Reply::Return(if flags.0 == 0 { E_INVALIDARG } else { DD_OK }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn page_lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::PageLock";
    surface(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(if flags.0 == 0 { DD_OK } else { E_INVALIDARG }))
}

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 実機どおり flags 0 なら DD_OK、他は E_INVALIDARG @test(sake::guests ddsurfq::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn page_unlock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::PageUnlock";
    surface(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(if flags.0 == 0 { DD_OK } else { E_INVALIDARG }))
}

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

/// 面に付けた `needed` バイトのデータを、`room` バイトの場所へ写すときの戻り値。
///
/// # 契約
/// - 後: 足りれば DD_OK、足りなければ DDERR_MOREDATA @kani(ddraw_private_data_needs_room) @test(sake::guests ddsurfq::the_default_host_matches_windows)
pub(super) const fn private_room(needed: u32, room: u32) -> u32 {
    if room < needed { DDERR_MOREDATA } else { DD_OK }
}
