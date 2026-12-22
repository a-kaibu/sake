//! ID3DBlob: Direct3D の DLL が結果のバイト列を渡す COM のオブジェクト。
//!
//! 同じ IID と同じ方法のオブジェクトを d3dcompiler_47・d3d10・d3d12・d3dx9 (ID3DXBuffer) が作るので、ここの一つだけを共有し、
//! 他の DLL は自分の needs.rs から [`put`] を呼ぶ (sake-lint one-blob)。

use kome::Resource;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3dcompilerCase;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::{IID_IUNKNOWN, S_OK, guid};

use super::{D3dcompiler, needs, vtables};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_ID3DBlob。
const IID_ID3DBLOB: [u8; 16] = guid(0x8BA5_FB08, 0x5195, 0x40E2, [0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02]);

/// ID3DBlob の中身 (プロセスのヒープのブロック)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Blob {
    /// ブロックの先頭。
    pub(super) data: u32,
    /// バイト数。
    pub(super) size: u32,
}

/// `size` バイトの中身の、参照 1 の ID3DBlob を作り、番地と中身の先頭を返す。
///
/// # 契約
/// - 拒む: ヒープのブロックを取れなければ `None`。区画を取れなければ `Limit`
/// - 後: 新しい ID3DBlob の番地と、中身の先頭 (中身は書いていない) @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32) -> Result<Option<(u32, u32)>, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, D3dcompiler>, size: u32) -> Result<Option<(u32, u32)>, End> {
    let Some(data) = needs::heap_alloc(ctx, size)? else { return Ok(None) };
    let addr = ctx.com_object(&vtables::ID3DBLOB)?;
    ctx.dll_mut().blobs.counted_insert(addr, Blob { data, size });
    Ok(Some((addr, data)))
}

/// `bytes` を中身にした参照 1 の ID3DBlob を作り、出力先 `out` へ書く。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: `bytes` を持つ新しい ID3DBlob のポインタを書いた @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
pub(in crate::win) fn put(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    let size = u32::try_from(bytes.len()).map_err(|_| End::Limit(Resource::BackingBytes))?;
    let (addr, data) = create(ctx, size)?.ok_or(End::Limit(Resource::BackingBytes))?;
    match ctx.write_or_raise(Va::new(data), bytes)? {
        Ok(()) => ctx.write_or_raise(out, &addr.to_le_bytes()),
        Err(reply) => Ok(Err(reply)),
    }
}

/// `this` の ID3DBlob の中身。
///
/// # 契約
/// - 拒む: ID3DBlob でないポインタなら `End`
/// - 後: 中身の番地と大きさ @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_blob_contents)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3dcompiler>, &str, u32) -> Result<Blob, End>)]
fn blob(ctx: &Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Blob, End> {
    ctx.dll().blobs.counted_value(this).ok_or(unsupported(api, D3dcompilerCase::NotBlob))
}

/// 照会 `wanted` が ID3DBlob の持つインターフェイスか。
///
/// # 契約
/// - 後: IUnknown と ID3DBlob だけが真 @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_blob_interfaces)
///
/// 篩型で絞らない: どの IID でも (比べるだけ)
#[flux_rs::spec(fn(&[u8; _]) -> bool)]
pub(super) fn answers(wanted: &[u8; 16]) -> bool {
    *wanted == IID_IUNKNOWN || *wanted == IID_ID3DBLOB
}

/// ID3DBlob::QueryInterface。
///
/// # 契約
/// - 拒む: ID3DBlob でないポインタなら `End`。出力先に書けないか IID を読めなければ access violation
/// - 後: 先に出力先へ NULL を書いてから IID を読む。IUnknown と ID3DBlob は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL のまま E_NOINTERFACE。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, iid, out): (u32, Va, Va)) -> Result<Reply, End> {
    blob(ctx, "ID3DBlob::QueryInterface", this)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if !answers(&wanted) {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    ctx.dll_mut().blobs.counted_add(this)?;
    Ok(match ctx.write_or_raise(out, &this.to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// ID3DBlob::AddRef。
///
/// # 契約
/// - 拒む: ID3DBlob でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    blob(ctx, "ID3DBlob::AddRef", this)?;
    Ok(Reply::Return(ctx.dll_mut().blobs.counted_add(this)?))
}

/// ID3DBlob::Release。
///
/// # 契約
/// - 拒む: ID3DBlob でないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 なら中身のブロックと区画を空ける。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    blob(ctx, "ID3DBlob::Release", this)?;
    let (left, last) = ctx.dll_mut().blobs.counted_release(this)?;
    if let Some(blob) = last {
        needs::heap_free(ctx, blob.data)?;
        ctx.free_com_object(this)?;
    }
    Ok(Reply::Return(left))
}

/// ID3DBlob::GetBufferPointer。
///
/// # 契約
/// - 拒む: ID3DBlob でないポインタなら `End`
/// - 後: 中身の先頭の番地 (大きさ 0 でも NULL でない)。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_buffer_pointer(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(blob(ctx, "ID3DBlob::GetBufferPointer", this)?.data))
}

/// ID3DBlob::GetBufferSize。
///
/// # 契約
/// - 拒む: ID3DBlob でないポインタなら `End`
/// - 後: 作ったときに頼まれたバイト数。最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_buffer_size(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(blob(ctx, "ID3DBlob::GetBufferSize", this)?.size))
}
