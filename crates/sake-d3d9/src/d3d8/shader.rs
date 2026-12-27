//! 頂点シェーダーと画素シェーダーの番号と、その定数。
//!
//! 実機 (guest/d3d8state.golden): 頂点シェーダーの番号は 3 からの奇数、画素シェーダーは 1 からの数で、どちらも空いている最も小さい物。
//! SetVertexShader の偶数は頂点の形 (D3DFVF_*) で、どの値も受ける。据えているシェーダーを消すと 0 に戻る。

use sake_d3d9_core::d3d8::address::{Registers, byte_len};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, DataLength, Flags, Index, ShaderNumber};
use super::block::lowest_free;
use super::device::Device;
use super::image::{get_words, put_words};
use sake_d3d9_core::d3d8::shading::{CODE_END, DECLARATION_END, Fault, VERTEX_CONSTANTS, check_pixel_code, parse_vertex_code, code_tail, declaration_tail, parse_declaration};
use super::state::{Key, set_value};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake::win::state;

/// 頂点シェーダーの定数の並び。
const VERTEX_BANK: Bank = Bank { key: Key::VertexConstant, count: VERTEX_CONSTANTS };
/// 画素シェーダーの定数の並び。
const PIXEL_BANK: Bank = Bank { key: Key::PixelConstant, count: 8 };
/// 測った CreateVertexShader の使い道 (0・1・D3DUSAGE_SOFTWAREPROCESSING)。
const USAGES: [u32; 3] = [0, 1, 0x10];
/// シェーダーの語の数の限り。
const LONGEST: usize = 0x1_0000;

/// 頂点シェーダー。
#[derive(Debug, Save)]
pub(super) struct VertexShader {
    /// 宣言の語。
    #[save(1)]
    pub(super) declaration: Vec<u32>,
    /// コードの語。固定の計算なら空。
    #[save(2)]
    pub(super) function: Vec<u32>,
    /// 据えるときに置く定数。
    #[save(3)]
    constants: Vec<(u32, [u32; 4])>,
}

impl Device {
    /// 状態 `key` の値 `handle` が、シェーダーの番号なら作ってあるか。
    ///
    /// # 契約
    /// - 後: シェーダーの番号でない状態、頂点の形、0、作ってある番号なら真 @test(sake::guests d3d8state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    pub(super) fn shader_exists(&self, key: Key, handle: u32) -> bool {
        match key {
            Key::VertexShader => handle.is_multiple_of(2) || self.vertex_shaders.contains_key(&handle),
            Key::PixelShader => handle == 0 || self.pixel_shaders.contains_key(&handle),
            Key::Render(_) | Key::Stage(..) | Key::Transform(_) | Key::Material | Key::Viewport | Key::Light(_) | Key::LightOn(_) | Key::Plane(_) | Key::Texture(_) | Key::Stream(_) | Key::Indices | Key::VertexConstant(_) | Key::PixelConstant(_) | Key::Palette => true,
        }
    }
}

/// `from` から、終わりの語 `end` までの語を読む。`tail` は語の後ろに続く値だけの語の数。
///
/// # 契約
/// - 拒む: 読めないか、長すぎれば `api` の `End`
/// - 後: 終わりの語までの全ての語 @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, fn(u32) -> u32) -> Result<Vec<u32>, End>)]
fn read_tokens(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32, end: u32, tail: fn(u32) -> u32) -> Result<Vec<u32>, End> {
    let mut words = Vec::new();
    let mut at = from;
    let mut plain: u32 = 0;
    while words.len() < LONGEST {
        let [word] = get_words(ctx, api, at)?;
        words.push(word);
        at = at.checked_add(4).ok_or(unsupported(api, D3d8Case::UnreadableArgs))?;
        plain = match plain.checked_sub(1) {
            Some(left) => left,
            None if word == end => return Ok(words),
            None => tail(word),
        };
    }
    Err(unsupported(api, D3d8Case::ShaderToken))
}

/// シェーダーの検査の答え `checked` を、実機が拒む物とそれ以外に分ける。
///
/// # 契約
/// - 拒む: 測っていない語なら `api` の `End`
/// - 後: 通れば値、実機が拒めば `None` @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
fn accepted<T>(api: &'static str, checked: Result<T, Fault>) -> Result<Option<T>, End> {
    match checked {
        Ok(value) => Ok(Some(value)),
        Err(Fault::Invalid) => Ok(None),
        Err(Fault::Unmeasured) => Err(unsupported(api, D3d8Case::ShaderToken)),
    }
}

/// IDirect3DDevice8::CreateVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない使い道か語、読めない引数、書けない出力先なら `End`
/// - 後: 番号を書いて D3D_OK。実機が拒む宣言かコードは何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — シェーダーを足した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn create_vertex_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, declaration, function, out, usage): (ComObject, Va, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateVertexShader";
    ctx.dll().device(API, this.0)?;
    if !USAGES.contains(&usage.0) {
        return Err(unsupported(API, D3d8Case::ShaderToken));
    }
    let declaration = read_tokens(ctx, API, declaration.get(), DECLARATION_END, declaration_tail)?;
    let function = if function.get() == 0 { Vec::new() } else { read_tokens(ctx, API, function.get(), CODE_END, code_tail)? };
    let Some(declared) = accepted(API, parse_declaration(&declaration))? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !function.is_empty() && accepted(API, parse_vertex_code(&function, declared.inputs))?.is_none() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shaders = &mut ctx.dll_mut().device_mut(API, this.0)?.vertex_shaders;
    let handle = lowest_free(shaders, 3, 2).ok_or(End::Limit(kome::Resource::Objects))?;
    shaders.insert(handle, VertexShader { declaration, function, constants: declared.constants });
    put_words(ctx, API, out.get(), &[handle])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、作っていない番号 (実機は落ちる) なら `End`
/// - 後: 番号か頂点の形を据え、宣言の定数を置いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を据えた後で定数を置く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber)) -> Result<Reply, End>)]
pub(super) fn set_vertex_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle): (ComObject, ShaderNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetVertexShader";
    let device = ctx.dll().device(API, this.0)?;
    if !device.shader_exists(Key::VertexShader, handle.0) {
        return Err(unsupported(API, D3d8Case::ShaderHandle));
    }
    let constants = device.vertex_shaders.get(&handle.0).map(|shader| shader.constants.clone()).absent_default(Absent::NotFound);
    set_value(ctx, API, this.0, Key::VertexShader, vec![handle.0])?;
    for (register, value) in constants {
        set_value(ctx, API, this.0, Key::VertexConstant(register), value.to_vec())?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の状態 `key` の初めの語を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ `api` の `End`
/// - 後: 書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Key, u32) -> Result<Reply, End>)]
fn give_word(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, key: Key, out: u32) -> Result<Reply, End> {
    let word = ctx.dll().device(api, this)?.state.word(key, 0);
    put_words(ctx, api, out, &[word])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 据えた番号か頂点の形 (初めは 0) を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetVertexShader";
    give_word(ctx, API, this.0, Key::VertexShader, out.get())
}

/// 装置 `this` の据えている番号 `key` が `handle` なら 0 に戻す。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: `key` の値は `handle` でない @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d8, &str, u32, Key, u32) -> Result<(), End>)]
fn unset(d3d: &mut D3d8, api: &'static str, this: u32, key: Key, handle: u32) -> Result<(), End> {
    let state = &mut d3d.device_mut(api, this)?.state;
    if state.word(key, 0) == handle {
        state.values.insert(key, vec![0]);
    }
    Ok(())
}

/// IDirect3DDevice8::DeleteVertexShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 番号を空けて D3D_OK。据えていれば 0 に戻す。作っていない番号と頂点の形は INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を空けた後で装置を引けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber)) -> Result<Reply, End>)]
pub(super) fn delete_vertex_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle): (ComObject, ShaderNumber)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DeleteVertexShader";
    if ctx.dll_mut().device_mut(API, this.0)?.vertex_shaders.remove(&handle.0).is_none() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    unset(ctx.dll_mut(), API, this.0, Key::VertexShader, handle.0)?;
    Ok(Reply::Return(D3D_OK))
}

/// 語 `words` と、そのバイト数を書く。
///
/// # 契約
/// - 拒む: 読めない大きさ、足りない大きさ (実機は落ちる)、書けない出力先なら `api` の `End`
/// - 後: バイト数を `size` へ、`data` が 0 でなければ語を `data` へ書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, &[u32], u32, u32) -> Result<Reply, End>)]
fn give_tokens(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, words: &[u32], data: u32, size: u32) -> Result<Reply, End> {
    let len = byte_len(words.len()).ok_or(state("シェーダーの語のバイト数"))?;
    let [room] = get_words(ctx, api, size)?;
    if data != 0 {
        if room < len {
            return Err(unsupported(api, D3d8Case::ShaderSize));
        }
        put_words(ctx, api, data, words)?;
    }
    put_words(ctx, api, size, &[len])?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の頂点シェーダー `handle`。
///
/// # 契約
/// - 拒む: 装置でないか、作っていない番号 (実機は落ちる) なら `api` の `End`
/// - 後: シェーダー @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn vertex_shader<'a>(d3d: &'a D3d8, api: &'static str, this: u32, handle: u32) -> Result<&'a VertexShader, End> {
    d3d.device(api, this)?.vertex_shaders.get(&handle).ok_or(unsupported(api, D3d8Case::ShaderHandle))
}

/// IDirect3DDevice8::GetVertexShaderDeclaration。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、足りない大きさ、書けない出力先なら `End`
/// - 後: 宣言の語とバイト数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader_declaration(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetVertexShaderDeclaration";
    let words = vertex_shader(ctx.dll(), API, this.0, handle.0)?.declaration.clone();
    give_tokens(ctx, API, &words, data.get(), size.0)
}

/// IDirect3DDevice8::GetVertexShaderFunction。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、作っていない番号、足りない大きさ、書けない出力先なら `End`
/// - 後: コードの語とバイト数 (固定の計算なら 0) を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader_function(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetVertexShaderFunction";
    let words = vertex_shader(ctx.dll(), API, this.0, handle.0)?.function.clone();
    give_tokens(ctx, API, &words, data.get(), size.0)
}

/// シェーダーの定数の並び。
struct Bank {
    /// 番号の値の置き場所。
    key: fn(u32) -> Key,
    /// 定数の数。
    count: u32,
}

/// 定数 `first` から `count` 個を `data` から読んで据える。
///
/// # 契約
/// - 拒む: 装置でない、数を越える番号、読めない引数なら `api` の `End`
/// - 後: 据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, &Bank, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_constants(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, bank: &Bank, (first, data, count): (u32, u32, u32)) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    let asked = Registers { first, count, limit: bank.count };
    let range = asked.range().ok_or(unsupported(api, D3d8Case::ConstantIndex))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(data), asked.bytes()).or_unsupported(api, D3d8Case::UnreadableArgs)?;
    for (register, value) in range.zip(bytes.as_chunks::<16>().0) {
        let words = value.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        set_value(ctx, api, this, (bank.key)(register), words)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 定数 `first` から `count` 個を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、数を越える番号、書けない出力先なら `api` の `End`
/// - 後: 書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, &Bank, (u32, u32, u32)) -> Result<Reply, End>)]
fn give_constants(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, bank: &Bank, (first, out, count): (u32, u32, u32)) -> Result<Reply, End> {
    let state = &ctx.dll().device(api, this)?.state;
    let asked = Registers { first, count, limit: bank.count };
    let range = asked.range().ok_or(unsupported(api, D3d8Case::ConstantIndex))?;
    let mut words = Vec::new();
    for register in range {
        for at in 0..4 {
            words.push(state.word((bank.key)(register), at));
        }
    }
    put_words(ctx, api, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetVertexShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、96 を越える番号、読めない引数なら `End`
/// - 後: 定数を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_vertex_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, data, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetVertexShaderConstant";
    set_constants(ctx, API, this.0, &VERTEX_BANK, (first.0, data.get(), count.0))
}

/// IDirect3DDevice8::GetVertexShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、96 を越える番号、書けない出力先なら `End`
/// - 後: 定数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetVertexShaderConstant";
    give_constants(ctx, API, this.0, &VERTEX_BANK, (first.0, out.get(), count.0))
}

/// IDirect3DDevice8::CreatePixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない語、読めない引数、書けない出力先なら `End`
/// - 後: 番号を書いて D3D_OK。実機が拒む版は何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — シェーダーを足した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, function, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreatePixelShader";
    ctx.dll().device(API, this.0)?;
    let function = read_tokens(ctx, API, function.get(), CODE_END, code_tail)?;
    if accepted(API, check_pixel_code(&function))?.is_none() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shaders = &mut ctx.dll_mut().device_mut(API, this.0)?.pixel_shaders;
    let handle = lowest_free(shaders, 1, 1).ok_or(End::Limit(kome::Resource::Objects))?;
    shaders.insert(handle, function);
    put_words(ctx, API, out.get(), &[handle])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetPixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、作っていない番号なら `End`
/// - 後: 番号か 0 を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を据える途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber)) -> Result<Reply, End>)]
pub(super) fn set_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle): (ComObject, ShaderNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPixelShader";
    give_word(ctx, API, this.0, Key::PixelShader, out.get())
}

/// IDirect3DDevice8::DeletePixelShader。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 番号を空けて D3D_OK。据えていれば 0 に戻す。作っていない番号は INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を空けた後で装置を引けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber)) -> Result<Reply, End>)]
pub(super) fn delete_pixel_shader(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle): (ComObject, ShaderNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader_function(ctx: &mut Ctx<'_, '_, D3d8>, (this, handle, data, size): (ComObject, ShaderNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPixelShaderFunction";
    let words = ctx.dll().device(API, this.0)?.pixel_shaders.get(&handle.0).cloned().ok_or(unsupported(API, D3d8Case::ShaderHandle))?;
    give_tokens(ctx, API, &words, data.get(), size.0)
}

/// IDirect3DDevice8::SetPixelShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 を越える番号、読めない引数なら `End`
/// - 後: 定数を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_pixel_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, data, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetPixelShaderConstant";
    set_constants(ctx, API, this.0, &PIXEL_BANK, (first.0, data.get(), count.0))
}

/// IDirect3DDevice8::GetPixelShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 を越える番号、書けない出力先なら `End`
/// - 後: 定数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetPixelShaderConstant";
    give_constants(ctx, API, this.0, &PIXEL_BANK, (first.0, out.get(), count.0))
}
