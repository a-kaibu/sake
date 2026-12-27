//! 画素シェーダーの番号の方法。

use sake_winapi::args::{ComObject, DataLength, ShaderNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{D3d8Case, Deviced, Devices, Fixed, Key, Parts, Series, accepted, device, give_tokens, give_word, lowest_free, read_tokens, refused, shader_exists, unset, write_words};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d8::shading::{CODE_END, check_pixel_code, code_tail};

/// IDirect3DDevice8::CreatePixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない語、読めない引数、書けない出力先なら止まる
/// - 後: 番号を書いて D3D_OK。実機が拒む版は何も書かず INVALIDCALL @test(super::tests::a_pixel_shader_comes_back)
/// - 失敗: 変えうる objects — シェーダーを足した後で書けずに止まる
pub fn create_pixel_shader<K: Deviced>(state: Devices<'_, K>, (this, function, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let function = read_tokens(&mut guest, function, CODE_END, code_tail)?;
    if accepted(check_pixel_code(&function))?.is_none() {
        return Ok(Answer::new(INVALIDCALL));
    }
    let shaders = device.pixel_shaders;
    let handle = lowest_free(shaders, Series { first: 1, step: 1 }).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    shaders.insert(handle, function);
    write_words(&mut guest, out, &[handle])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetPixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、作っていない番号なら止まる
/// - 後: 番号か 0 を据えて D3D_OK @test(super::tests::a_pixel_shader_comes_back)
pub fn set_pixel_shader<K: Deviced>(state: Devices<'_, K>, (this, handle): (ComObject, ShaderNumber)) -> Result<Answer, Halt> {
    let Parts { state, vertex_shaders, pixel_shaders, .. } = device(state.objects, this)?;
    if !shader_exists(Key::PixelShader, handle.0, vertex_shaders, pixel_shaders) {
        return Err(refused(D3d8Case::ShaderHandle));
    }
    state.set_fixed(Fixed::PixelShader, vec![handle.0]);
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetPixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 据えた番号 (初めは 0) を書いて D3D_OK @test(super::tests::a_pixel_shader_comes_back)
pub fn get_pixel_shader<K: Deviced>(state: Devices<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    give_word(device(objects, this)?.state, &mut guest, Key::PixelShader, out)
}

/// IDirect3DDevice8::DeletePixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 番号を空けて D3D_OK。据えていれば 0 に戻す。作っていない番号は INVALIDCALL @test(super::tests::a_pixel_shader_comes_back)
pub fn delete_pixel_shader<K: Deviced>(state: Devices<'_, K>, (this, handle): (ComObject, ShaderNumber)) -> Result<Answer, Halt> {
    let device = device(state.objects, this)?;
    if device.pixel_shaders.remove(&handle.0).is_none() {
        return Ok(Answer::new(INVALIDCALL));
    }
    unset(device.state, Key::PixelShader, handle.0);
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetPixelShaderFunction。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、足りない大きさ、書けない出力先なら止まる
/// - 後: コードの語とバイト数を書いて D3D_OK @test(super::tests::a_pixel_shader_comes_back)
pub fn get_pixel_shader_function<K: Deviced>(state: Devices<'_, K>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let words = device.pixel_shaders.get(&handle.0).ok_or_else(|| refused(D3d8Case::ShaderHandle))?;
    give_tokens(&mut guest, words, data, size.0)
}
