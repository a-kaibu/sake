//! 画素シェーダーの呼び出し。

use super::*;

/// IDirect3DDevice8::CreatePixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない語、読めない引数、書けない出力先なら `End`
/// - 後: 番号を書いて D3D_OK。実機が拒む版は何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — シェーダーを足した後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn create_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, function, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreatePixelShader";
    ctx.dll().device(API, this.0)?;
    let function = read_tokens(ctx, API, function.get(), CODE_END, code_tail)?;
    if accepted(API, check_pixel_code(&function))?.is_none() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shaders = &mut ctx.dll_mut().device_mut(API, this.0)?.pixel_shaders;
    let handle = lowest_free(shaders, Series { first: 1, step: 1 }).ok_or(End::Limit(kome::Resource::Objects))?;
    shaders.insert(handle, function);
    put_words(ctx, API, out.get(), &[handle])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetPixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、作っていない番号なら `End`
/// - 後: 番号か 0 を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn set_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle): (ComObject, ShaderNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetPixelShader";
    if !ctx.dll().device(API, this.0)?.shader_exists(Key::PixelShader, handle.0) {
        return Err(unsupported(API, D3d8Case::ShaderHandle));
    }
    set_value(ctx, API, this.0, Key::PixelShader, vec![handle.0])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetPixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 据えた番号 (初めは 0) を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPixelShader";
    give_word(ctx, API, this.0, Key::PixelShader, out.get())
}

/// IDirect3DDevice8::DeletePixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 番号を空けて D3D_OK。据えていれば 0 に戻す。作っていない番号は INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 番号を空けた後で装置を引けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn delete_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle): (ComObject, ShaderNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DeletePixelShader";
    if ctx.dll_mut().device_mut(API, this.0)?.pixel_shaders.remove(&handle.0).is_none() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    unset(ctx.dll_mut(), API, this.0, Key::PixelShader, handle.0)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetPixelShaderFunction。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、足りない大きさ、書けない出力先なら `End`
/// - 後: コードの語とバイト数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_pixel_shader_function(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPixelShaderFunction";
    let words = ctx.dll().device(API, this.0)?.pixel_shaders.get(&handle.0).cloned().ok_or(unsupported(API, D3d8Case::ShaderHandle))?;
    give_tokens(ctx, API, &words, data.get(), size.0)
}

/// IDirect3DDevice8::SetPixelShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 を越える番号、読めない引数なら `End`
/// - 後: 定数を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn set_pixel_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, data, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetPixelShaderConstant";
    set_constants(ctx, API, this.0, &PIXEL_BANK, (first.0, data.get(), count.0))
}

/// IDirect3DDevice8::GetPixelShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 を越える番号、書けない出力先なら `End`
/// - 後: 定数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_pixel_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPixelShaderConstant";
    give_constants(ctx, API, this.0, &PIXEL_BANK, (first.0, out.get(), count.0))
}
