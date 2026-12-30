//! 切り取り面、ビューポート、その他の固定の機能の状態。

use super::*;

/// IDirect3DDevice9::SetClipPlane。
///
/// # 契約
/// - 拒む: 装置でない、据えられる数を超える番号、読めない面なら `End`
/// - 後: 面の式は渡した四語 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_clip_plane(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, plane): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetClipPlane";
    if index.0 >= PLANES {
        return Err(unsupported(API, D3d9Case::PlaneIndex));
    }
    adopt::<4>(ctx, API, this.0, Key::Plane(index.0), plane.get())
}

/// IDirect3DDevice9::GetClipPlane。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、書けない出力先なら `End`
/// - 後: 面の式 (据えていなければ 0)。6 番と 7 番も 0 で読める @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_clip_plane(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetClipPlane";
    if !Key::Plane(index.0).known() {
        return Err(unsupported(API, D3d9Case::PlaneIndex));
    }
    show(ctx, API, this.0, Key::Plane(index.0), out.get())
}

/// IDirect3DDevice9::SetClipStatus。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `End`
/// - 後: 切り取りの結果は渡した二語。ブロックの記録中も装置の値が変わる @test(sake::guests d3d9param::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_clip_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, status): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetClipStatus";
    ctx.dll().device(API, this.0)?;
    let words = get_words(ctx, API, status.get())?;
    let device = ctx.dll_mut().device_mut(API, this.0)?;
    device.clip_status = words;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetClipStatus。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 切り取りの結果の二語 (設定していなければ 0 と 0xFFFFFFFF) @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_clip_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetClipStatus";
    let words = ctx.dll().device(API, this.0)?.clip_status;
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetViewport。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `End`
/// - 後: 視野は渡した範囲で、浅い奥行きは [`Viewport::new`] が開く @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_viewport(ctx: &mut Ctx<'_, '_, D3d9>, (this, from): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetViewport";
    ctx.dll().device(API, this.0)?;
    let words = Viewport::new(get_words(ctx, API, from.get())?).words();
    set_value(ctx, API, this.0, Key::Viewport, words.as_slice().into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetViewport。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の視野 @test(sake::guests d3d9frame::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_viewport(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetViewport", this.0, Key::Viewport, out.get())
}

/// IDirect3DDevice9::SetScissorRect。
///
/// # 契約
/// - 拒む: 装置でないか、読めない矩形なら `End`
/// - 後: 切り取りの矩形は渡した四語のまま (描く先の外でも、裏返っていても) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_scissor_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, rect): (ComObject, Va)) -> Result<Reply, End> {
    adopt::<4>(ctx, "IDirect3DDevice9::SetScissorRect", this.0, Key::Scissor, rect.get())
}

/// IDirect3DDevice9::GetScissorRect。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の切り取りの矩形 (設定していなければ描く先の全体) @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_scissor_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetScissorRect", this.0, Key::Scissor, out.get())
}

/// IDirect3DDevice9::SetNPatchMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 面の分け方の細かさは渡した値のまま @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_n_patch_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, segments): (ComObject, SingleBits)) -> Result<Reply, End> {
    set_value(ctx, "IDirect3DDevice9::SetNPatchMode", this.0, Key::Patch, segments.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetNPatchMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 今の細かさ (設定していなければ 0) を ST(0) で返す @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_n_patch_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let device = ctx.dll().device("IDirect3DDevice9::GetNPatchMode", this.0)?;
    Ok(Reply::ReturnSingle(device.state.word(Key::Patch).absent(Absent::Unset, 0)))
}

/// IDirect3DDevice9::SetSoftwareVertexProcessing。装置はいつも頂点をハードウェアで処理する振る舞いで作る。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 なら D3D_OK、他は INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_software_vertex_processing(ctx: &mut Ctx<'_, '_, D3d9>, (this, software): (ComObject, Bool32)) -> Result<Reply, End> {
    require_hardware_vertices(ctx.dll(), "IDirect3DDevice9::SetSoftwareVertexProcessing", this.0)?;
    Ok(Reply::Return(if software.0 == 0 { D3D_OK } else { INVALIDCALL }))
}

/// IDirect3DDevice9::GetSoftwareVertexProcessing。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない振る舞いの装置なら `End`
/// - 後: 0 @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_software_vertex_processing(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetSoftwareVertexProcessing";
    require_hardware_vertices(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(0))
}

/// IDirect3DDevice9::SetPaletteEntries。
///
/// # 契約
/// - 拒む: 装置でないか、読めない色なら `End`
/// - 後: 番号のパレットは渡した 256 色のまま @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_palette_entries(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, entries): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetPaletteEntries";
    ctx.dll().device(API, this.0)?;
    let colors: [u32; COLORS] = get_words(ctx, API, entries.get())?;
    let device = ctx.dll_mut().device_mut(API, this.0)?;
    device.palettes.insert(index.0, Box::new(colors));
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetPaletteEntries。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 据えた 256 色を書いて D3D_OK。色を据えていない番号ならアクセス違反の例外 @test(sake::guests d3d9reset::the_default_host_matches_windows) @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_palette_entries(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetPaletteEntries";
    let Some(colors) = ctx.dll().device(API, this.0)?.palettes.get(&index.0).cloned() else {
        // 実機の d3d9.dll は、色を据えていない番号の表を読むとアクセス違反を起こす。
        return get_or_raise::<1>(ctx, 0)?.err().ok_or(state("番地 0 が読めた"));
    };
    put_words(ctx, API, out.get(), colors.as_slice())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: 装置でないか、色を決めていない番号 (実機ではプロセスが落ちる) なら `End`
/// - 後: 今のパレットは `index` 番 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn set_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d9>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetCurrentTexturePalette";
    if !ctx.dll().device(API, this.0)?.palettes.contains_key(&index.0) {
        return Err(unsupported(API, D3d9Case::PaletteUnset));
    }
    set_value(ctx, API, this.0, Key::Palette, index.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今のパレットの番号 (設定していなければ 0xFFFF) @test(sake::guests d3d9param::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d9) fn get_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    show(ctx, "IDirect3DDevice9::GetCurrentTexturePalette", this.0, Key::Palette, out.get())
}

/// 装置 `this` の頂点の計算が GPU だけであることを確かめる。
///
/// # 契約
/// - 拒む: 装置でないか、D3DCREATE_HARDWARE_VERTEXPROCESSING の無い振る舞いの旗なら `api` の `End`
/// - 後: 頂点の計算を CPU へ替えられない装置 @test(sake::guests d3d9param::the_default_host_matches_windows)
fn require_hardware_vertices(d3d: &D3d9, api: &'static str, this: u32) -> Result<(), End> {
    if d3d.device(api, this)?.hardware_vertices() { Ok(()) } else { Err(unsupported(api, D3d9Case::DeviceBehavior)) }
}
