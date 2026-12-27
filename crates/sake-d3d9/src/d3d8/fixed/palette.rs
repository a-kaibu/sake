//! パレットの呼び出し。

use super::*;

/// IDirect3DDevice8::SetPaletteEntries。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めないパレットなら `End`
/// - 後: パレットを覚えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn set_palette_entries(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, entries): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetPaletteEntries";
    ctx.dll().device(API, this.0)?;
    let words: [u32; 256] = get_words(ctx, API, entries.get())?;
    ctx.dll_mut().device_mut(API, this.0)?.palettes.insert(index.0, words.to_vec());
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetPaletteEntries。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、据えていないパレット (実機は落ちる)、書けない出力先なら `End`
/// - 後: パレットを書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_palette_entries(ctx: &mut Ctx<'_, '_, D3d8>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPaletteEntries";
    let entries = ctx.dll().device(API, this.0)?.palettes.get(&index.0).cloned().ok_or(unsupported(API, D3d8Case::PaletteUnset))?;
    put_words(ctx, API, out.get(), &entries)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 番号を据えて D3D_OK (パレットを据えていない番号も) @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn set_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d8>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetCurrentTexturePalette";
    ctx.dll().device(API, this.0)?;
    set_value(ctx, API, this.0, Key::Palette, vec![index.0])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 番号 (初めは 0xffff) を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_current_texture_palette(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetCurrentTexturePalette";
    give_value(ctx, API, this.0, Key::Palette, out.get())
}
