//! シェーダーのコードを読む関数の表。読み方は [`sake_d3dx9_core::shader`] にあり、ここはゲストのメモリを読み書きする。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Fourcc;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_num::len32;
use sake_d3dx9_core::address::{Stride, dword_length};
use sake_d3dx9_core::shader::{self as read, Refusal, Side};

use super::D3dx9;
use crate::d3dx9::cases::D3dx9Case;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 6] = [
    api!(D3dx9, "D3DXFindShaderComment", find_comment),
    api!(D3dx9, "D3DXGetShaderInputSemantics", input_semantics),
    api!(D3dx9, "D3DXGetShaderOutputSemantics", output_semantics),
    api!(D3dx9, "D3DXGetShaderSamplers", samplers),
    api!(D3dx9, "D3DXGetShaderSize", size),
    api!(D3dx9, "D3DXGetShaderVersion", version),
];

/// D3D_OK。
const OK: u32 = 0;
/// S_FALSE。
const FALSE: u32 = 1;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;

/// 読みの止まり方。
enum Stop {
    /// ゲストに返す答え (読めない番地の access violation)。
    Answer(Reply),
    /// 止める。
    End(End),
}

impl From<End> for Stop {
    fn from(end: End) -> Self {
        Stop::End(end)
    }
}

/// ゲストの番地 `code` のコードを、終わりの語まで読む。
///
/// # 契約
/// - 拒む: 読めない語なら access violation の答え
/// - 後: 版の語から終わりの語までの列 @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
fn load(ctx: &mut Ctx<'_, '_, D3dx9>, code: Va) -> Result<Vec<u32>, Stop> {
    read::gather(|at| {
        let from = Va::new(Stride { base: code.get(), step: 4 }.at(at));
        ctx.read_or_raise::<u32>(from)?.map_err(Stop::Answer)
    })
}

/// `load` の止まり方を、関数の答えにする。
fn answered(stop: Stop) -> Result<Reply, End> {
    match stop {
        Stop::Answer(reply) => Ok(reply),
        Stop::End(end) => Err(end),
    }
}

/// 出力先 `to` (NULL なら書かない) に語の列を書く。
fn put(ctx: &mut Ctx<'_, '_, D3dx9>, to: Va, words: &[u32]) -> Result<Result<(), Reply>, End> {
    if to.get() == 0 {
        return Ok(Ok(()));
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    ctx.write_or_raise(to, &bytes)
}

/// D3DXGetShaderSize — コードの終わりの語までのバイト数。NULL は 0。
///
/// # 契約
/// - 拒む: 読めないコードは access violation
/// - 後: 版の語から終わりの語までのバイト数 @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va,)) -> Result<Reply, End>)]
fn size(ctx: &mut Ctx<'_, '_, D3dx9>, (code,): (Va,)) -> Result<Reply, End> {
    if code.get() == 0 {
        return Ok(Reply::Return(0));
    }
    match load(ctx, code) {
        Ok(words) => Ok(Reply::Return(dword_length(words.len()).ok_or(state("コードの長さ"))?)),
        Err(stop) => answered(stop),
    }
}

/// D3DXGetShaderVersion — コードの初めの語。NULL は 0。
///
/// # 契約
/// - 拒む: 読めないコードは access violation
/// - 後: 初めの語 @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va,)) -> Result<Reply, End>)]
fn version(ctx: &mut Ctx<'_, '_, D3dx9>, (code,): (Va,)) -> Result<Reply, End> {
    if code.get() == 0 {
        return Ok(Reply::Return(0));
    }
    Ok(match ctx.read_or_raise::<u32>(code)? {
        Ok(word) => Reply::Return(word),
        Err(raised) => raised,
    })
}

/// D3DXFindShaderComment — 目印の注釈の本体の番地とバイト数。
///
/// # 契約
/// - 拒む: 読めないコードと書けない出力先は access violation
/// - 後: NULL のコードは INVALIDCALL、シェーダーでない版は D3DXERR_INVALIDDATA、無ければ S_FALSE で、どれも出力先に 0 を書く。在れば番地と長さを書いて D3D_OK @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Fourcc, Va, Va)) -> Result<Reply, End>)]
fn find_comment(ctx: &mut Ctx<'_, '_, D3dx9>, (code, four, data, bytes): (Va, Fourcc, Va, Va)) -> Result<Reply, End> {
    let (result, at, length) = if code.get() == 0 {
        (INVALIDCALL, 0, 0)
    } else {
        let words = match load(ctx, code) {
            Ok(words) => words,
            Err(stop) => return answered(stop),
        };
        match read::comment(&words, four.0) {
            Ok(Some((offset, size))) => (OK, Stride { base: code.get(), step: 1 }.at(offset), size),
            Ok(None) => (FALSE, 0, 0),
            Err(Refusal::NotShader) => (INVALIDDATA, 0, 0),
            Err(Refusal::Unmeasured) => return Err(unsupported("D3DXFindShaderComment", D3dx9Case::UnmeasuredShader)),
        }
    };
    for (to, word) in [(data, at), (bytes, length)] {
        if let Err(reply) = put(ctx, to, &[word])? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(result))
}

/// 意味の並びを `to` に、個数を `count` に書く。
fn semantics(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, side: Side, (code, to, count): (Va, Va, Va)) -> Result<Reply, End> {
    let (result, listed) = if code.get() == 0 {
        // NULL のコードは個数も書かない。
        return Ok(Reply::Return(INVALIDCALL));
    } else {
        let words = match load(ctx, code) {
            Ok(words) => words,
            Err(stop) => return answered(stop),
        };
        match read::semantics(&words, side) {
            Ok(listed) => (OK, listed),
            Err(Refusal::NotShader) => (INVALIDDATA, Vec::new()),
            Err(Refusal::Unmeasured) => return Err(unsupported(api, D3dx9Case::UnmeasuredShader)),
        }
    };
    let pairs: Vec<u32> = listed.iter().flat_map(|(usage, index)| [*usage, *index]).collect();
    if !pairs.is_empty()
        && let Err(reply) = put(ctx, to, &pairs)?
    {
        return Ok(reply);
    }
    if let Err(reply) = put(ctx, count, &[len32(listed.len()).ok_or(state("意味の数"))?])? {
        return Ok(reply);
    }
    Ok(Reply::Return(result))
}

/// D3DXGetShaderInputSemantics — 入力の使い方と番号。
///
/// # 契約
/// - 拒む: 読めないコードと書けない出力先は access violation。測っていないコードなら `End`
/// - 後: [`read::semantics`] の入力の並びと個数を書いて D3D_OK。NULL のコードは何も書かず INVALIDCALL、シェーダーでない版は個数 0 で D3DXERR_INVALIDDATA @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn input_semantics(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va)) -> Result<Reply, End> {
    semantics(ctx, "D3DXGetShaderInputSemantics", Side::Input, args)
}

/// D3DXGetShaderOutputSemantics — 出力の使い方と番号。
///
/// # 契約
/// - 拒む: [`input_semantics`] と同じ
/// - 後: [`read::semantics`] の出力の並びと個数を書いて D3D_OK。他は [`input_semantics`] と同じ @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn output_semantics(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va)) -> Result<Reply, End> {
    semantics(ctx, "D3DXGetShaderOutputSemantics", Side::Output, args)
}

/// D3DXGetShaderSamplers — 定数の表のサンプラーの名前の番地と個数。
///
/// # 契約
/// - 拒む: NULL か読めないコードと書けない出力先は access violation。壊れた定数の表なら `End`
/// - 後: コードの中の名前の番地を表の順に書き、個数を書いて D3D_OK。シェーダーでない版は個数 0 で D3DXERR_INVALIDDATA @test(sake::guests d3dxshader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前の番地を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
fn samplers(ctx: &mut Ctx<'_, '_, D3dx9>, (code, names, count): (Va, Va, Va)) -> Result<Reply, End> {
    // NULL のコードは、実機も番地 0 を読んで止まる。
    let words = match load(ctx, code) {
        Ok(words) => words,
        Err(stop) => return answered(stop),
    };
    let (result, found) = match read::samplers(&words) {
        Ok(found) => (OK, found),
        Err(Refusal::NotShader) => (INVALIDDATA, Vec::new()),
        Err(Refusal::Unmeasured) => return Err(unsupported("D3DXGetShaderSamplers", D3dx9Case::UnmeasuredShader)),
    };
    let pointers: Vec<u32> = found.iter().map(|offset| Stride { base: code.get(), step: 1 }.at(*offset)).collect();
    if !pointers.is_empty()
        && let Err(reply) = put(ctx, names, &pointers)?
    {
        return Ok(reply);
    }
    if let Err(reply) = put(ctx, count, &[len32(pointers.len()).ok_or(state("サンプラーの数"))?])? {
        return Ok(reply);
    }
    Ok(Reply::Return(result))
}
