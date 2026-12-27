//! 転送が読み書きする画素の帯。

use super::*;

/// 面の矩形の行の帯をゲストのメモリから読む: 帯の先頭の番地、帯の並び、帯の中の矩形、内容。
pub(in crate::ddraw) struct Band {
    /// 帯を読んだ面。書き戻すと、主面なら画面に見せる。
    pub(in crate::ddraw) surface: u32,
    pub(in crate::ddraw) addr: u32,
    pub(in crate::ddraw) plane: Plane,
    pub(in crate::ddraw) rect: Rect,
    pub(in crate::ddraw) bytes: Vec<u8>,
}

/// 矩形の行の帯の番地・並び・帯の中へ動かした矩形と、その画素のバイト列。
pub(in crate::ddraw) fn read_band(process: ProcessId, env: &mut Env<'_>, api: &'static str, (id, surface): (u32, &Surface), rect: Rect) -> Result<Band, End> {
    let pixels = pixels_of(surface, api)?;
    let top = u32::try_from(rect.top).map_err(|_| state("帯の上"))?;
    let bottom = u32::try_from(rect.bottom).map_err(|_| state("帯の下"))?;
    let (addr, plane) = surface.plane.band_from(pixels, top..bottom).ok_or(state("面の外の帯"))?;
    let Ok(bytes) = abi::read_vec(process, env, Va::new(addr), host_len(plane.bytes())).or_fault()? else {
        return Err(state("面の画素を読めない"));
    };
    Ok(Band { surface: id, addr, plane, rect: rect.moved_back(Point { x: 0, y: rect.top }).ok_or(state("帯の中の矩形"))?, bytes })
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

/// 転送元の矩形の帯と、そのすぐ前の 3 バイト。
pub(in crate::ddraw) struct Origin {
    pub(in crate::ddraw) band: Band,
    pub(in crate::ddraw) lead: [u8; 3],
}

impl Origin {
    /// 転送に渡す形。
    pub(in crate::ddraw) fn source(&self) -> Source<'_> {
        Source { bytes: &self.band.bytes, plane: self.band.plane, lead: self.lead }
    }
}

/// 転送元の面 `id` の、転送の読む画素を読む。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Transfer) -> Result<Origin, End>)]
pub(in crate::ddraw) fn read_origin(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, id: u32, transfer: Transfer) -> Result<Origin, End> {
    let band = read_surface_band(ctx, api, id, transfer.from)?;
    let mut lead = [0u8; 3];
    if transfer.within.extra > 0 && transfer.from.top > 0 {
        let at = band.addr.checked_sub(3).ok_or(state("帯の前の番地"))?;
        lead.copy_from_slice(&read_in(ctx, api, at, 3)?);
    }
    Ok(Origin { band, lead })
}
