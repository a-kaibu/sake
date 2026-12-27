//! 頂点シェーダーと画素シェーダーの番号の方法。
//!
//! 実機 (guest/d3d8state.golden): 頂点シェーダーの番号は 3 からの奇数、画素シェーダーは 1 からの数で、どちらも空いている最も小さい物。
//! SetVertexShader の偶数は頂点の形 (D3DFVF_*) で、どの値も受ける。据えているシェーダーを消すと 0 に戻る。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags, ShaderNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::address::byte_len;
use super::block::{Series, lowest_free};
use super::cases::D3d8Case;
use super::fixed::{Deviced, Devices, Parts, device};
use super::shading::{CODE_END, DECLARATION_END, Fault, code_tail, declaration_tail, parse_declaration, parse_vertex_code};
use super::state::{Fixed, Key, State};
use super::words::{read_words, write_words};
use crate::common::{D3D_OK, INVALIDCALL};
use sake_core::end::Broken;

mod constants;
mod pixel;
#[cfg(test)]
mod tests;

pub use self::constants::{get_pixel_shader_constant, get_vertex_shader_constant, set_pixel_shader_constant, set_vertex_shader_constant};
pub use self::pixel::{create_pixel_shader, delete_pixel_shader, get_pixel_shader, get_pixel_shader_function, set_pixel_shader};

/// 測った CreateVertexShader の使い道 (0・1・D3DUSAGE_SOFTWAREPROCESSING)。
const USAGES: [u32; 3] = [0, 1, 0x10];
/// シェーダーの語の数の限り。
const LONGEST: usize = 0x1_0000;

/// 頂点シェーダー。
#[derive(Debug, Save)]
pub struct VertexShader {
    /// 宣言の語。
    pub declaration: Vec<u32>,
    /// コードの語。固定の計算なら空。
    pub function: Vec<u32>,
    /// 据えるときに置く定数。
    pub constants: Vec<(u32, [u32; 4])>,
}

/// 状態 `key` の値 `handle` が、シェーダーの番号なら作ってあるか。
///
/// # 契約
/// - 後: シェーダーの番号でない状態、頂点の形、0、作ってある番号なら真 @test(tests::only_made_handles_exist)
#[must_use]
pub fn shader_exists(key: Key, handle: u32, vertex: &BTreeMap<u32, VertexShader>, pixel: &BTreeMap<u32, Vec<u32>>) -> bool {
    match key {
        Key::VertexShader => handle.is_multiple_of(2) || vertex.contains_key(&handle),
        Key::PixelShader => handle == 0 || pixel.contains_key(&handle),
        Key::Render(_) | Key::Stage(..) | Key::Transform(_) | Key::Material | Key::Viewport | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::Texture(_) | Key::Stream(_) | Key::Indices | Key::VertexConstant(_) | Key::PixelConstant(_) | Key::Palette => true,
    }
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// `from` から、終わりの語 `end` までの語を読む。`tail` は語の後ろに続く値だけの語の数。
///
/// # 契約
/// - 拒む: 読めないか、長すぎれば止まる
/// - 後: 終わりの語までの全ての語 @test(tests::a_shader_comes_back)
fn read_tokens(guest: &mut Guest<'_>, from: Va, end: u32, tail: fn(u32) -> u32) -> Result<Vec<u32>, Halt> {
    let mut words = Vec::new();
    let mut at = from.get();
    let mut plain: u32 = 0;
    while words.len() < LONGEST {
        let [word] = read_words(guest, Va::new(at))?;
        words.push(word);
        at = at.checked_add(4).ok_or_else(|| refused(D3d8Case::UnreadableArgs))?;
        plain = match plain.checked_sub(1) {
            Some(left) => left,
            None if word == end => return Ok(words),
            None => tail(word),
        };
    }
    Err(refused(D3d8Case::ShaderToken))
}

/// シェーダーの検査の答え `checked` を、実機が拒む物とそれ以外に分ける。
///
/// # 契約
/// - 拒む: 測っていない語なら止まる
/// - 後: 通れば値、実機が拒めば `None` @test(tests::a_shader_comes_back)
fn accepted<T>(checked: Result<T, Fault>) -> Result<Option<T>, Halt> {
    match checked {
        Ok(value) => Ok(Some(value)),
        Err(Fault::Invalid) => Ok(None),
        Err(Fault::Unmeasured) => Err(refused(D3d8Case::ShaderToken)),
    }
}

/// IDirect3DDevice8::CreateVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない使い道か語、読めない引数、書けない出力先なら止まる
/// - 後: 番号を書いて D3D_OK。実機が拒む宣言かコードは何も書かず INVALIDCALL @test(tests::a_shader_comes_back)
/// - 失敗: 変えうる objects — シェーダーを足した後で書けずに止まる
pub fn create_vertex_shader<K: Deviced>(state: Devices<'_, K>, (this, declaration, function, out, usage): (ComObject, Va, Va, Va, Flags)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    if !USAGES.contains(&usage.0) {
        return Err(refused(D3d8Case::ShaderToken));
    }
    let declaration = read_tokens(&mut guest, declaration, DECLARATION_END, declaration_tail)?;
    let function = if function.get() == 0 { Vec::new() } else { read_tokens(&mut guest, function, CODE_END, code_tail)? };
    let Some(declared) = accepted(parse_declaration(&declaration))? else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if !function.is_empty() && accepted(parse_vertex_code(&function, declared.inputs))?.is_none() {
        return Ok(Answer::new(INVALIDCALL));
    }
    let shaders = device.vertex_shaders;
    let handle = lowest_free(shaders, Series { first: 3, step: 2 }).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    shaders.insert(handle, VertexShader { declaration, function, constants: declared.constants });
    write_words(&mut guest, out, &[handle])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、作っていない番号 (実機は落ちる) なら止まる
/// - 後: 番号か頂点の形を据え、宣言の定数を置いて D3D_OK @test(tests::a_shader_comes_back)
pub fn set_vertex_shader<K: Deviced>(state: Devices<'_, K>, (this, handle): (ComObject, ShaderNumber)) -> Result<Answer, Halt> {
    let Parts { state, vertex_shaders, pixel_shaders, .. } = device(state.objects, this)?;
    if !shader_exists(Key::VertexShader, handle.0, vertex_shaders, pixel_shaders) {
        return Err(refused(D3d8Case::ShaderHandle));
    }
    state.set_fixed(Fixed::VertexShader, vec![handle.0]);
    for (register, value) in vertex_shaders.get(&handle.0).into_iter().flat_map(|shader| &shader.constants) {
        state.set_fixed(Fixed::VertexConstant(*register), value.to_vec());
    }
    Ok(Answer::new(D3D_OK))
}

/// 装置の状態 `state` の `key` の初めの語を `out` へ書く。
fn give_word(state: &State, guest: &mut Guest<'_>, key: Key, out: Va) -> Result<Answer, Halt> {
    write_words(guest, out, &[state.word(key, 0)])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 据えた番号か頂点の形 (初めは 0) を書いて D3D_OK @test(tests::a_shader_comes_back)
pub fn get_vertex_shader<K: Deviced>(state: Devices<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    give_word(device(objects, this)?.state, &mut guest, Key::VertexShader, out)
}

/// 据えている番号 `key` が `handle` なら 0 に戻す。塊の記録を通さずに装置の値を変える。
///
/// # 契約
/// - 後: `key` の値は `handle` でない @test(tests::a_deleted_shader_is_unset)
fn unset(state: &mut State, key: Key, handle: u32) {
    if state.word(key, 0) == handle {
        state.values.insert(key, vec![0]);
    }
}

/// IDirect3DDevice8::DeleteVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 番号を空けて D3D_OK。据えていれば 0 に戻す。作っていない番号と頂点の形は INVALIDCALL @test(tests::a_deleted_shader_is_unset)
pub fn delete_vertex_shader<K: Deviced>(state: Devices<'_, K>, (this, handle): (ComObject, ShaderNumber)) -> Result<Answer, Halt> {
    let device = device(state.objects, this)?;
    if device.vertex_shaders.remove(&handle.0).is_none() {
        return Ok(Answer::new(INVALIDCALL));
    }
    unset(device.state, Key::VertexShader, handle.0);
    Ok(Answer::new(D3D_OK))
}

/// 語 `words` と、そのバイト数を書く。
///
/// # 契約
/// - 拒む: 読めない大きさ、足りない大きさ (実機は落ちる)、書けない出力先なら止まる
/// - 後: バイト数を `size` へ、`data` が 0 でなければ語を `data` へ書いて D3D_OK @test(tests::a_shader_comes_back)
fn give_tokens(guest: &mut Guest<'_>, words: &[u32], data: Va, size: u32) -> Result<Answer, Halt> {
    let len = byte_len(words.len()).ok_or(Halt::Broken(Broken::State("シェーダーの語のバイト数")))?;
    let [room] = read_words(guest, Va::new(size))?;
    if data.get() != 0 {
        if room < len {
            return Err(refused(D3d8Case::ShaderSize));
        }
        write_words(guest, data, words)?;
    }
    write_words(guest, Va::new(size), &[len])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetVertexShaderDeclaration。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、足りない大きさ、書けない出力先なら止まる
/// - 後: 宣言の語とバイト数を書いて D3D_OK @test(tests::a_shader_comes_back)
pub fn get_vertex_shader_declaration<K: Deviced>(state: Devices<'_, K>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let shader = device.vertex_shaders.get(&handle.0).ok_or_else(|| refused(D3d8Case::ShaderHandle))?;
    give_tokens(&mut guest, &shader.declaration, data, size.0)
}

/// IDirect3DDevice8::GetVertexShaderFunction。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、足りない大きさ、書けない出力先なら止まる
/// - 後: コードの語とバイト数 (固定の計算なら 0) を書いて D3D_OK @test(tests::a_shader_comes_back)
pub fn get_vertex_shader_function<K: Deviced>(state: Devices<'_, K>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let shader = device.vertex_shaders.get(&handle.0).ok_or_else(|| refused(D3d8Case::ShaderHandle))?;
    give_tokens(&mut guest, &shader.function, data, size.0)
}
