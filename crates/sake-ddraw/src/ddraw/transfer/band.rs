//! まだ core に移していない描画が読み書きする画素の帯。

use kome::ProcessId;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake::win::{Env, state};
use sake_ddraw_core::transfer::band::Band;
use sake_raster::surface::plane::Rect;

use super::{Ddraw, present};
use crate::ddraw::api::surface;
use crate::ddraw::Surface;

/// 矩形の行の帯の番地・並び・帯の中へ動かした矩形と、その画素のバイト列。
pub(in crate::ddraw) fn read_band(process: ProcessId, env: &mut Env<'_>, api: &'static str, ends: (u32, &Surface), rect: Rect) -> Result<Band, End> {
    let mut band = Band::locate(ends, rect).map_err(|halt| ended(api, halt))?;
    let Ok(bytes) = abi::read_vec(process, env, Va::new(band.addr), host_len(band.plane.bytes())).or_fault()? else {
        return Err(state("面の画素を読めない"));
    };
    band.bytes = bytes;
    Ok(band)
}

/// 面 `id` の矩形の行の帯を読む ([`read_band`] を自分の状態とゲストのメモリを同時に借りて呼ぶ)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Rect) -> Result<Band, End>)]
pub(in crate::ddraw) fn read_surface_band(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, id: u32, rect: Rect) -> Result<Band, End> {
    let process = ctx.process();
    let (ddraw, _, env) = ctx.parts();
    read_band(process, env, api, (id, surface(ddraw, api, id)?), rect)
}

/// 帯のバイト列をその番地へ書き、排他の協調レベルの主面なら画面に見せる。
pub(in crate::ddraw) fn write_band(ctx: &mut Ctx<'_, '_, Ddraw>, band: &Band) -> Result<(), End> {
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(band.addr), &band.bytes).or_fault()?.is_err() {
        return Err(state("面の画素へ書けない"));
    }
    present(ctx, band.surface)
}
