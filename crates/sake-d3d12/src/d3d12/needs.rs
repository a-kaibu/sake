//! d3d12 が他の DLL とプロセス全体に頼むこと。d3d12 の処理の関数が自分の状態 ([`super::D3d12`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use kome::Resource;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::d3dcompiler::blob;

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
    ctx.heap_alloc(len)?.ok_or(End::Limit(Resource::BackingBytes))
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
    blob::put(&mut ctx.beside(), out, bytes)
}
