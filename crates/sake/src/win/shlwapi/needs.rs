//! shlwapi が他の DLL とプロセス全体に頼むこと。shlwapi の処理の関数が自分の状態 ([`super::Shlwapi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::ThreadId;

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::compare;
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
