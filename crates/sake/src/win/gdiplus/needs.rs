//! gdiplus が他の DLL とプロセス全体に頼むこと。gdiplus の処理の関数が自分の状態 ([`super::Gdiplus`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::TlsReason;
use crate::win::ctx::Ctx;
use crate::win::kernel32::heap;

use super::Gdiplus;

/// スレッドが始まるときに知らせる DLL の初期化の関数か TLS の関数が、プロセスにあるか。
///
/// # 契約
/// - 拒む: TLS の関数の表を読めなければ `End`
/// - 後: 知らせる関数が一つでもあれば真 @test(sake::guests gdipstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読む途中で止まる (ゲストのメモリは読むだけ)
pub(super) fn threads_are_watched(ctx: &mut Ctx<'_, '_, Gdiplus>) -> Result<bool, End> {
    let (win, env) = ctx.whole();
    Ok(!win.notices(env, TlsReason::ThreadAttach)?.is_empty())
}

/// プロセスのヒープから `size` バイトのブロックを取る (GdipAlloc と絵の画素)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさのブロックの先頭。`zeroed` なら中身は全て 0 @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32, bool) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Gdiplus>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, zeroed)
}

/// [`heap_alloc`] で取ったブロック `start` を返す。
///
/// # 契約
/// - 前: `start` は [`heap_alloc`] が返して空けていないブロック @caller
/// - 拒む: ゲストが HeapFree で先に返していれば内部の不変条件の違反
/// - 後: ブロックを空いた範囲に戻した @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックでなければ止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<(), End>)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Gdiplus>, start: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::return_bytes(&mut Ctx::new(win, env, at), start, "GdipAlloc のブロック")
}
