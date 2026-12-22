//! imm32 が他の DLL とプロセス全体に頼むこと。imm32 の処理の関数が自分の状態 ([`super::Imm32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::Imm32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::Hwnd;

use super::Imm32;

/// ウィンドウ `hwnd` を作ったスレッド (user32 のウィンドウの表)。無いか壊したなら `None`。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `None`
/// - 後: 生きているウィンドウを作ったスレッド @test(sake::guests immctx::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Imm32>, Hwnd) -> Option<ThreadId>)]
pub(super) fn window_thread(ctx: &Ctx<'_, '_, Imm32>, hwnd: Hwnd) -> Option<ThreadId> {
    ctx.view().user32.window(hwnd.0).map(|window| window.thread)
}

/// 呼んだスレッドの既定の IME のウィンドウ (user32 の [`crate::win::user32::ime`])。
///
/// # 契約
/// - 拒む: [`crate::win::user32::imewnd::default_window`] の拒むもの
/// - 後: 既定の IME のウィンドウのハンドル、プロセスがウィンドウを一つも作っていなければ 0 @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きたときは何も書かない
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<Imm32>) -> Result<u32, End>)]
pub(super) fn default_ime_window(ctx: &mut Ctx<'_, '_, Imm32>) -> Result<u32, End> {
    let thread = ctx.thread();
    let (win, _) = ctx.whole();
    crate::win::user32::imewnd::default_window(&mut win.user32, thread)
}

/// 呼び出したスレッドのフォーカスのあるウィンドウへ WM_IME_NOTIFY の `codes` を順に送り、最後のエラーを 0 にして TRUE を返す。
///
/// # 契約
/// - 拒む: 入力文脈を外したウィンドウがフォーカスを持つなら `End` (Windows で測っていない)
/// - 後: フォーカスのあるウィンドウが無ければ送らずに TRUE @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — user32 の列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (そのまま送るだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, &str, Vec<u32>) -> Result<Reply, End>)]
pub(super) fn notify(ctx: &mut Ctx<'_, '_, Imm32>, api: &'static str, codes: Vec<u32>) -> Result<Reply, End> {
    let at = ctx.at();
    let focus = ctx.view().user32.queues.get(&at.thread).and_then(|queue| queue.focus.hwnd());
    if focus.is_some_and(|focus| ctx.dll().detached(focus)) {
        return Err(unsupported(api, Imm32Case::FocusDetached));
    }
    let (win, env) = ctx.whole();
    crate::win::user32::ime::notify(&mut Ctx::new(win, env, at), focus, codes)
}
