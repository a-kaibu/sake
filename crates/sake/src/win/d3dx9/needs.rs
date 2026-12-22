//! d3dx9 が他の DLL とプロセス全体に頼むこと。d3dx9 の処理の関数が自分の状態 ([`super::D3dx9`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::heap;
use crate::win::state;

use super::{Blob, D3dx9};

/// ID3DXBuffer の中身を置く `len` バイトのブロックをプロセスのヒープから取る。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらないか取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロック @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確かめて取るだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, usize) -> Result<Option<Blob>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, D3dx9>, len: usize) -> Result<Option<Blob>, End> {
    let Ok(size) = u32::try_from(len) else { return Ok(None) };
    let at = ctx.at();
    let (win, env) = ctx.whole();
    Ok(heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)?.and_then(|data| Blob::holding(data, len)))
}

/// [`heap_alloc`] で取ったブロック `start` をプロセスのヒープへ返す。
///
/// # 契約
/// - 前: `start` は [`heap_alloc`] が返して空けていないブロック @caller
/// - 拒む: ゲストが先に解放していれば内部の不変条件の違反
/// - 後: ブロックを空いた範囲に戻した @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックでなければ止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<(), End>)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, D3dx9>, start: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    if heap::free_bytes(&mut Ctx::new(win, env, at), start) { Ok(()) } else { Err(state("ID3DXBuffer の中身のブロック")) }
}
