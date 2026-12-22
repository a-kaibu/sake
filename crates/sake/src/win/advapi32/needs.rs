//! advapi32 が他の DLL とプロセス全体に頼むこと。advapi32 の処理の関数が自分の状態 ([`super::Advapi32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::heap;

use super::Advapi32;

/// プロセスのヒープから `size` バイトのブロックを取る (AllocateAndInitializeSid の SID。Windows も SID をプロセスのヒープに
/// 置き、FreeSid で返す)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests sidcheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープに頼むだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_block(ctx: &mut Ctx<'_, '_, Advapi32>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープのブロックの頼まれた大きさ (FreeSid が SID のブロックかを確かめる)。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(sake::guests sidcheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ヒープに問うだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32) -> Option<u32>)]
pub(super) fn heap_size(ctx: &mut Ctx<'_, '_, Advapi32>, start: u32) -> Option<u32> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::size_of(&Ctx::new(win, env, at), start)
}

/// プロセスのヒープのブロックを返す (FreeSid)。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(sake::guests sidcheck::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (ヒープに返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Advapi32>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}

/// 既定の ANSI コードページのバイト `bytes` の文字 (A 版の関数の文字列)。
///
/// # 契約
/// - 拒む: 変換できなければ `None`
/// - 後: MultiByteToWideChar(CP_ACP, 0) と同じ単位の並び @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (変換するだけ)
#[flux_rs::spec(fn(&Ctx<Advapi32>, &[u8]) -> Option<Vec<u16>>)]
pub(super) fn wide(ctx: &Ctx<'_, '_, Advapi32>, bytes: &[u8]) -> Option<Vec<u16>> {
    crate::win::kernel32::codepage::wide(bytes, ctx.core().code_page)
}
