//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

use sake_raster::geom::Size;
pub(super) use sake_ddraw_core::surface::describe;
use sake_ddraw_core::borrow::Surfaces;
use sake_winapi::guest::Guest;
use sake_raster::surface::plane::{Format, Plane};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;

use sake::win::state;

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

pub(super) const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;

