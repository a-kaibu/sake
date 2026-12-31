//! 面・色表・クリッパの方法: 記述、Lock と Unlock、色のキー、色表とクリッパを付けること、
//! 転送 (Blt・BltFast、塗りつぶし、主面への転送)、色表の色、クリッパのウィンドウ。

pub(super) use sake_ddraw_core::surface::describe;
use sake_ddraw_core::borrow::Surfaces;
use sake_winapi::guest::Guest;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;


/// 面の関数が借りるもの。
pub(super) fn surfaces<'a>(ctx: &'a mut Ctx<'_, '_, Ddraw>) -> Surfaces<'a> {
    let process = ctx.process();
    let (ddraw, _, _, env) = ctx.layers();
    Surfaces { table: &mut ddraw.table, guest: Guest::new(env, process) }
}


pub(super) const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;

