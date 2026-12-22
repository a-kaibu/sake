//! shlwapi が他の DLL とプロセス全体に頼むこと。shlwapi の処理の関数が自分の状態 ([`super::Shlwapi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::kernel32::{compare, heap};
use crate::win::user32::Hwnd;

use super::Shlwapi;

/// スレッド `thread` が COM を初期化しているか (ole32 の CoInitialize の回数)。
///
/// # 契約
/// - 後: 回数が 0 でなければ真 @test(sake::guests comboedit::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&Ctx<Shlwapi>, ThreadId) -> bool)]
pub(super) fn com_initialized(ctx: &Ctx<'_, '_, Shlwapi>, thread: ThreadId) -> bool {
    ctx.view().ole32.co_init.initialized(thread)
}

/// ウィンドウ `hwnd` がこのスレッド `thread` の Edit のコントロール (ComboBox の中の Edit を含む) か。
///
/// # 契約
/// - 拒む: 無いウィンドウ、他のスレッドのウィンドウ、Edit でないウィンドウは偽
/// - 後: `thread` が作った生きた Edit のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Shlwapi>, Hwnd, ThreadId) -> bool)]
pub(super) fn own_edit(ctx: &Ctx<'_, '_, Shlwapi>, hwnd: Hwnd, thread: ThreadId) -> bool {
    ctx.view().user32.edit_control(hwnd, thread)
}

/// UTF-16 の名前 `path` のファイルかディレクトリが有るか (kernel32 の GetFileAttributesW と同じ調べ方)。
///
/// # 契約
/// - 拒む: GetFileAttributesW の拒む名前は `api` の `Unsupported`
/// - 後: 有れば TRUE (最後のエラーは変えない)、無ければ GetFileAttributesW と同じ最後のエラーで FALSE @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::sig(fn(&mut Ctx<Shlwapi>, &str, u32) -> Result<Reply, End>)]
pub(super) fn file_exists(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, path: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::look::file_exists(&mut Ctx::new(win, env, at), api, path)
}

/// プロセスで初めて字を比べるなら、最後のエラーを 0 にする (kernel32 の並べ方の準備。CompareStringA・lstrcmpiA と同じもの)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 並べ方が準備済みになる。準備していなかったなら最後のエラーは 0 で、答えは真 @test(sake::guests strgrid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備済みにした後、最後のエラーを書く途中で止まる
pub(super) fn first_compare(ctx: &mut Ctx<'_, '_, Shlwapi>) -> Result<bool, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    compare::first_compare(&mut Ctx::new(win, env, at))
}

/// プロセスのヒープから `size` バイトのブロックを取る (`zeroed` なら 0 で埋める。SHStrDup の CoTaskMemAlloc、FDSA の LocalAlloc)。
///
/// # 契約
/// - 拒む: 確保できなければ `None`。領域を足す途中の失敗は `End`
/// - 後: 使っているブロックの先頭 @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, u32, bool) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Shlwapi>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, zeroed)
}

/// プロセスのヒープの使っているブロック `start` を返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Shlwapi>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}
