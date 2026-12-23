//! shlwapi が他の DLL とプロセス全体に頼むこと。shlwapi の処理の関数が自分の状態 ([`super::Shlwapi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::ThreadId;

use crate::end::End;
use crate::win::companions::Deed;
use crate::win::error::WinError;
use crate::win::ctx::Ctx;
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::look::{Looked, look};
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

/// 名前 `name` の属性 (`wide` なら UTF-16 の名前。kernel32 の GetFileAttributes と同じ見方)。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: [`look`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域を見る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, bool) -> Result<Looked, End>)]
pub(super) fn file_look(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, name: u32, wide: bool) -> Result<Looked, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    look(&mut Ctx::new(win, env, at), api, name, if wide { Chars::Wide } else { Chars::Ansi })
}

/// A の関数 `api` が文字列の字を歩くために、user32 を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::load_late`] の拒むもの
/// - 後: user32 が先に読み込まれていれば `None`、他は user32 の初期化が最後のエラーに書く値 @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::Windows::load_late`] の失敗
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str) -> Result<Option<WinError>, End>)]
pub(super) fn walk_characters(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str) -> Result<Option<WinError>, End> {
    ctx.whole().0.load_late(api, "user32", Deed::CharacterWalk)
}

/// 関数 `api` がメモリの上の流れを作るために、shcore と combase を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::load_late`] の拒むもの
/// - 後: combase が先に読み込まれていれば `None`、他は combase の初期化が最後のエラーに書く値 @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::Windows::load_late`] の失敗
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str) -> Result<Option<WinError>, End>)]
pub(super) fn load_streams(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str) -> Result<Option<WinError>, End> {
    ctx.whole().0.load_late(api, "combase", Deed::MemoryStream)
}
