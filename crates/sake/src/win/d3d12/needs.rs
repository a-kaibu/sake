//! d3d12 が他の DLL とプロセス全体に頼むこと。d3d12 の処理の関数が自分の状態 ([`super::D3d12`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::Resource;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::d3dcompiler::blob;
use crate::win::kernel32::heap;
use crate::win::state;

use super::D3d12;

/// 根の署名の記述を置く `len` バイトのブロックをプロセスのヒープから取る。
///
/// # 契約
/// - 拒む: 取れなければ `Limit`
/// - 後: 頼まれた大きさのブロックの番地 @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確かめて取るだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, u32) -> Result<u32, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, D3d12>, len: u32) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), len, false)?.ok_or(End::Limit(Resource::BackingBytes))
}

/// [`heap_alloc`] で取ったブロック `start` をプロセスのヒープへ返す。
///
/// # 契約
/// - 前: `start` は [`heap_alloc`] が返して空けていないブロック @caller
/// - 拒む: ゲストが先に解放していれば内部の不変条件の違反
/// - 後: ブロックを空いた範囲に戻した @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックでなければ止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, u32) -> Result<(), End>)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, D3d12>, start: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    if heap::free_bytes(&mut Ctx::new(win, env, at), start) { Ok(()) } else { Err(state("根の署名の記述のブロック")) }
}

/// `bytes` を中身にした参照 1 の ID3DBlob を作り、出力先 `out` へ書く。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: 新しい ID3DBlob のポインタを書いた @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地と中身はどの値でも (作って書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
pub(super) fn put_blob(ctx: &mut Ctx<'_, '_, D3d12>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    blob::put(&mut Ctx::new(win, env, at), out, bytes)
}
