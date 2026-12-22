//! imm32 が他の DLL とプロセス全体に頼むこと。imm32 の処理の関数が自分の状態 ([`super::Imm32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::user32::{self, Hwnd};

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

/// 呼んだスレッドのフォーカスのあるウィンドウ (user32 の待ち行列)。
///
/// # 契約
/// - 拒む: フォーカスが無ければ `None`
/// - 後: フォーカスのあるウィンドウ @test(sake::guests imewnd_matches_japanese_windows)
/// - 失敗: 何も変えない
pub(super) fn focus(ctx: &Ctx<'_, '_, Imm32>) -> Option<Hwnd> {
    ctx.view().user32.queues.get(&ctx.thread()).and_then(|queue| queue.focus.hwnd())
}

/// 入力文脈の変化 `notices` を、user32 の [`user32::ime::notify`] で `target` へ知らせる。
///
/// # 契約
/// - 拒む: [`user32::ime::notify`] の拒むものなら `End`
/// - 後: 知らせてから TRUE @test(sake::guests imewnd_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, Hwnd, [Option<u32>; 3]) -> Result<Reply, End>)]
pub(super) fn notify(ctx: &mut Ctx<'_, '_, Imm32>, target: Hwnd, notices: [Option<u32>; 3]) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    user32::ime::notify(&mut Ctx::new(win, env, at), target, notices)
}

/// 呼んだスレッドの既定の IME のウィンドウ (user32 の [`user32::imewnd::default_window`])。
///
/// # 契約
/// - 拒む: [`user32::imewnd::default_window`] の拒むものなら `End`
/// - 後: スレッドにウィンドウが無ければ `None` @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号が尽きたときは何も書かない
pub(super) fn default_window(ctx: &mut Ctx<'_, '_, Imm32>) -> Result<Option<Hwnd>, End> {
    let thread = ctx.thread();
    let (win, _) = ctx.whole();
    user32::imewnd::default_window(&mut win.user32, thread)
}

/// 無いウィンドウ `hwnd` の答え (user32 の [`user32::imewnd::missing`]): 0 と ERROR_INVALID_WINDOW_HANDLE。
///
/// # 契約
/// - 拒む: 既定の IME のウィンドウなら `End`
/// - 後: 最後のエラーを書いて 0 @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, Hwnd) -> Result<Reply, End>)]
pub(super) fn missing_window(ctx: &mut Ctx<'_, '_, Imm32>, hwnd: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    user32::imewnd::missing(&mut Ctx::new(win, env, at), hwnd.0, 0)
}
