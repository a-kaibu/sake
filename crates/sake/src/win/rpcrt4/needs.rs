//! rpcrt4 が他の DLL に頼むこと。rpcrt4 の処理の関数が自分の状態 ([`super::Rpcrt4`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::{codepage, heap};
pub(super) use crate::win::ole32::guidtext::{PLAIN_LEN, equality, plain_id, plain_text};

use super::Rpcrt4;

/// 次の版 4 の GUID (ole32 の CoCreateGuid と同じ列)。
///
/// # 契約
/// - 後: まだ渡していない GUID @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>) -> [u8; 16])]
pub(super) fn next_guid(ctx: &mut Ctx<'_, '_, Rpcrt4>) -> [u8; 16] {
    let (win, _) = ctx.whole();
    win.ole32.co_init.next_guid()
}

/// 既定のコードページのバイト `bytes` の、W の文字列。
///
/// # 契約
/// - 拒む: 文字にならないバイトがあれば `None`
/// - 後: 文字ごとの単位 @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Rpcrt4>, &[u8]) -> Option<Vec<u16>>)]
pub(super) fn widened(ctx: &Ctx<'_, '_, Rpcrt4>, bytes: &[u8]) -> Option<Vec<u16>> {
    codepage::wide(bytes, ctx.core().code_page)
}

/// プロセスのヒープの `size` バイトのブロック (UuidToString の文字列)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープが断る)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Rpcrt4>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープの使っているブロック `start` を解放する (RpcStringFree)。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (ヒープが確かめる)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Rpcrt4>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}
