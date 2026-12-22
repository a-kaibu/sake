//! d3dx9 の関数の表 (`D3DXAssembleShader`) と、ID3DXBuffer の方法。
//!
//! 文の組み立ては [`super::asm`] にあり、ここはゲストのメモリと最後のエラーを扱う。

use kome::Resource;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest as _};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::D3dx9Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::{IID_IUNKNOWN, S_OK, guid};

use super::asm::{Assembly, assemble};
use super::{Blob, D3dx9, needs, vtables};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [
    api!(D3dx9, "D3DXAssembleShader", assemble_shader),
];

/// D3DXSHADER_SKIPVALIDATION。
const SKIP_VALIDATION: u32 = 2;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_ID3DXBuffer。
const IID_ID3DXBUFFER: [u8; 16] = guid(0x8BA5_FB08, 0x5195, 0x40E2, [0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02]);

/// `bytes` を中身にした参照 1 の ID3DXBuffer を作り、出力先 `out` (NULL なら作らない) へ書く。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: `out` が NULL でなければ、`bytes` を持つ新しい ID3DXBuffer のポインタを書いた @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
fn put_blob(ctx: &mut Ctx<'_, '_, D3dx9>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    if out.get() == 0 {
        return Ok(Ok(()));
    }
    let blob = needs::heap_alloc(ctx, bytes.len())?.ok_or(End::Limit(Resource::BackingBytes))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(blob.data), bytes)? {
        return Ok(Err(reply));
    }
    let addr = ctx.com_object(&vtables::ID3DXBUFFER)?;
    ctx.dll_mut().blobs.counted_insert(addr, blob);
    ctx.write_or_raise(out, &addr.to_le_bytes())
}

/// D3DXAssembleShader — シェーダーの文を語の列に組み立てる。
///
/// # 契約
/// - 拒む: 定義の列か取り込みの口、[`D3dx9Case::OtherFlags`] の旗、読めない文、測っていない文と誤り、検査を省く旗の付いた誤りのある文なら `End`。出力先に書けなければ access violation
/// - 後: NULL の文は空の文と同じ。[`assemble`] の語の ID3DXBuffer と S_OK か、NULL と失敗の値。知らせの文は終わりの 0 まで含む ID3DXBuffer。NULL の出力先には書かない。最後のエラーはプロセスで初めての呼び出しだけが 0 にする @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (u32, u32, u32, u32, u32, Va, Va)) -> Result<Reply, End>)]
fn assemble_shader(ctx: &mut Ctx<'_, '_, D3dx9>, (source, len, defines, include, flags, shader, messages): (u32, u32, u32, u32, u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "D3DXAssembleShader";
    if defines != 0 || include != 0 {
        return Err(unsupported(API, D3dx9Case::DefinesOrInclude));
    }
    if flags & !SKIP_VALIDATION != 0 {
        return Err(unsupported(API, D3dx9Case::OtherFlags));
    }
    let text = if source == 0 {
        Vec::new()
    } else {
        abi::read_vec(ctx.process(), ctx.env(), Va::new(source), crate::guest::host_len(len)).or_unsupported(API, D3dx9Case::UnreadableSource)?
    };
    let Assembly { outcome, messages: said } = assemble(&text).map_err(|case| unsupported(API, case))?;
    let (result, words) = match outcome {
        Ok(words) => (S_OK, Some(words)),
        Err(_) if flags != 0 => return Err(unsupported(API, D3dx9Case::SkippedErrors)),
        Err(result) => (result, None),
    };
    if !core::mem::replace(&mut ctx.dll_mut().assembled, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let made = match words {
        Some(words) => {
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            put_blob(ctx, shader, &bytes)?
        }
        None if shader.get() == 0 => Ok(()),
        None => ctx.write_or_raise(shader, &[0; 4])?,
    };
    if let Err(reply) = made {
        return Ok(reply);
    }
    let mut said = said.into_bytes();
    said.push(0);
    Ok(match put_blob(ctx, messages, &said)? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// `this` の ID3DXBuffer の中身。
///
/// # 契約
/// - 拒む: ID3DXBuffer でないポインタなら `End`
/// - 後: 中身の番地と大きさ @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3dx9>, &str, u32) -> Result<Blob, End>)]
fn blob(ctx: &Ctx<'_, '_, D3dx9>, api: &'static str, this: u32) -> Result<Blob, End> {
    ctx.dll().blobs.counted_value(this).ok_or(unsupported(api, D3dx9Case::NotBuffer))
}

/// ID3DXBuffer::QueryInterface。
///
/// # 契約
/// - 拒む: ID3DXBuffer でないポインタ、NULL の IID か出力先なら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: IUnknown と ID3DXBuffer は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, D3dx9>, (this, iid, out): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3DXBuffer::QueryInterface";
    blob(ctx, API, this)?;
    if iid.get() == 0 || out.get() == 0 {
        return Err(unsupported(API, D3dx9Case::NullInterfaceOut));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let (found, result) = if wanted == IID_IUNKNOWN || wanted == IID_ID3DXBUFFER {
        ctx.dll_mut().blobs.counted_add(this)?;
        (this, S_OK)
    } else {
        (0, E_NOINTERFACE)
    };
    Ok(match ctx.write_or_raise(out, &found.to_le_bytes())? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// ID3DXBuffer::AddRef。
///
/// # 契約
/// - 拒む: ID3DXBuffer でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (u32,)) -> Result<Reply, End> {
    blob(ctx, "ID3DXBuffer::AddRef", this)?;
    Ok(Reply::Return(ctx.dll_mut().blobs.counted_add(this)?))
}

/// ID3DXBuffer::Release。
///
/// # 契約
/// - 拒む: ID3DXBuffer でないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 なら中身のブロックと区画を空ける。最後のエラーは変えない @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (u32,)) -> Result<Reply, End> {
    blob(ctx, "ID3DXBuffer::Release", this)?;
    let (left, last) = ctx.dll_mut().blobs.counted_release(this)?;
    if let Some(blob) = last {
        needs::heap_free(ctx, blob.data)?;
        ctx.free_com_object(this)?;
    }
    Ok(Reply::Return(left))
}

/// ID3DXBuffer::GetBufferPointer。
///
/// # 契約
/// - 拒む: ID3DXBuffer でないポインタなら `End`
/// - 後: 中身の先頭の番地。最後のエラーは変えない @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_buffer_pointer(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(blob(ctx, "ID3DXBuffer::GetBufferPointer", this)?.data))
}

/// ID3DXBuffer::GetBufferSize。
///
/// # 契約
/// - 拒む: ID3DXBuffer でないポインタなら `End`
/// - 後: 中身のバイト数 (知らせの文は終わりの 0 を含む)。最後のエラーは変えない @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_buffer_size(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(blob(ctx, "ID3DXBuffer::GetBufferSize", this)?.size))
}
