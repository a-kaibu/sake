//! IDirect3DDevice7 のテクスチャの読み込み。

use super::*;

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、面でないポインタ、形式の違う面、読めない引数なら `End`
/// - 後: どちらかがテクスチャでない、上の面の大きさが違う、転送元の矩形が空か外、転送先が外なら
///   DDERR_INVALIDPARAMS。そうでなければ転送元の矩形を同じ大きさで転送先の点へ写す。point/rect が NULL なら
///   原点と面全体。flags は立体テクスチャでない面では検査しない (実機: d3d7load.golden)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn load(ctx: &mut Ctx<'_, '_, Ddraw>, (this, dst, point, src, rect, _flags): (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::Load";
    let _ = device7(ctx.dll(), API, this.0)?;
    let (dst_plane, dst_format, dst_texture) = {
        let surface = surface(ctx.dll(), API, dst.0)?;
        (surface.plane, surface.described, surface.is(crate::ddraw::DDSCAPS_TEXTURE))
    };
    let (src_plane, src_format, src_texture) = {
        let surface = surface(ctx.dll(), API, src.0)?;
        (surface.plane, surface.described, surface.is(crate::ddraw::DDSCAPS_TEXTURE))
    };
    if !dst_texture || !src_texture || dst_plane.width() != src_plane.width() || dst_plane.height() != src_plane.height() {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    if !dst_format.same(&src_format) || !dst_plane.format().is_flat() {
        return Err(unsupported(API, DdrawCase::LoadMixedTextureFormats));
    }
    let from = read_rect(ctx, API, rect.get())?.absent(Absent::Omitted, src_plane.bounds());
    if !src_plane.contains(from) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let (x, y) = if point.get() == 0 {
        (0, 0)
    } else {
        let words: [u32; 2] = read_words(ctx, API, point.get())?;
        (i32::from_le_bytes(words[0].to_le_bytes()), i32::from_le_bytes(words[1].to_le_bytes()))
    };
    let Some(to) = placed_at(Point { x, y }, &from) else {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    };
    if !dst_plane.contains(to) {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    load_surface(ctx, API, dst.0, src.0, from, to)?;
    Ok(Reply::Return(DD_OK))
}

