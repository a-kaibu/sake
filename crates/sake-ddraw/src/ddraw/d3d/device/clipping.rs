//! IDirect3DDevice7 のクリップ・情報・テクスチャの読み込み。

use super::*;

/// flags 2・記憶した status・x/y の extents の 6 つの DWORD を書いて DD_OK。z の 2 つの DWORD は。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_clip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipStatus";
    let dev = device7(ctx.dll(), API, this.0)?;
    let (status, extents) = dev.clip_status;
    let [x1, x2, y1, y2] = extents;
    write_words(ctx, API, out.get(), &[2, status, x1, x2, y1, y2])?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: size 0 は 0x88760082。それ以外は出力を 0 で埋め、info 1 から 3 は 1 (S_FALSE)、
///   他は E_FAIL (実機: d3d7load.golden — RGB エミュレーションでは texture manager の情報を持たない)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_info(ctx: &mut Ctx<'_, '_, Ddraw>, (this, info, out, size): (ComObject, ValueType, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetInfo";
    const E_FAIL: u32 = 0x8000_4005;
    const DDERR_INVALIDPARAMS_82: u32 = 0x8876_0082;
    let _ = device7(ctx.dll(), API, this.0)?;
    if size.0 == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS_82));
    }
    let zeros = vec![0u8; sake::guest::host_len(size.0)];
    write_out(ctx, API, out.get(), &zeros)?;
    if (1..=3).contains(&info.0) {
        Ok(Reply::Return(1))
    } else {
        Ok(Reply::Return(E_FAIL))
    }
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない入力なら `End`
/// - 後: flags に 0x3 の外のビットがあれば状態を変えず E_INVALIDARG。flags のビット 1 なら status を、
///   ビット 2 なら x/y の extents を記憶して DD_OK。flags 0 は何も変えない。順序の逆転・NaN もそのまま入る
///   (実機: d3d7clip.golden) @test(sake::guests d3d7clip::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_clip_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, ptr): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipStatus";
    let _ = device7(ctx.dll(), API, this.0)?;
    let [flags, status] = read_words(ctx, API, ptr.get())?;
    // 版 2 はどの旗も受けて、ビット 2 と 4 のどちらでも範囲を覚える (実機: d3d6count.golden)。
    let (refused, ranged) = match device7(ctx.dll(), API, this.0)?.early.as_ref().map(|early| early.edition) {
        None => (!3, 2),
        Some(Edition::Third) => (4, 2),
        Some(Edition::First { .. } | Edition::Second) => (0, 6),
    };
    if flags & refused != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let extents: [u32; 4] = if flags & ranged != 0 { read_words(ctx, API, ptr.get().saturating_add(8))? } else { [0; 4] };
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    if flags & 1 != 0 {
        dev.clip_status.0 = status;
    }
    if flags & ranged != 0 {
        dev.clip_status.1 = extents;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない入力なら `End`
/// - 後: index の面に 4 つの float のビットを記憶して DD_OK。実機は index を検査しない
///   (d3d7clip.golden の cp-set99) @test(sake::guests d3d7clip::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_clip_plane(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, ptr): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetClipPlane";
    let _ = device7(ctx.dll(), API, this.0)?;
    let plane: [u32; 4] = read_words(ctx, API, ptr.get())?;
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    if let Some(entry) = dev.clip_planes.iter_mut().find(|(at, _)| *at == index.0) {
        entry.1 = plane;
    } else {
        dev.clip_planes.push((index.0, plane));
    }
    Ok(Reply::Return(DD_OK))
}

/// 記憶した index の面を書いて DD_OK。0 から 31 の未設定の面は 0 (実機: d3d7clip.golden の cpd*)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_clip_plane(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetClipPlane";
    let dev = device7(ctx.dll(), API, this.0)?;
    let plane = dev.clip_planes.iter().find(|(at, _)| *at == index.0).map(|(_, plane)| *plane).absent(Absent::Windows("d3d7clip"), [0u32; 4]);
    write_words(ctx, API, out.get(), &plane)?;
    Ok(Reply::Return(DD_OK))
}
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

/// DD_OK (実機: d3d7misc.golden の preload — NULL でも頂点バッファでも DD_OK)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn pre_load(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _object): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::PreLoad";
    let _ = device7(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(DD_OK))
}
