//! msdmo が他の DLL に頼むこと。msdmo の処理の関数が自分の状態 ([`super::Msdmo`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::heap;

use super::Msdmo;

/// CoTaskMemAlloc のブロック (プロセスのヒープの `size` バイト)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープが断る)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Msdmo>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// CoTaskMemFree: プロセスのヒープの使っているブロック `start` を解放する。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (ヒープが確かめる)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Msdmo>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}
