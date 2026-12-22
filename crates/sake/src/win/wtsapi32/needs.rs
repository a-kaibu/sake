//! wtsapi32 が他の DLL とプロセス全体に頼むこと。wtsapi32 の処理の関数が自分の状態 ([`super::Wtsapi32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::ThreadId;

use crate::win::ctx::Ctx;
use crate::win::user32::Hwnd;

use super::Wtsapi32;

/// ウィンドウ `hwnd` を作ったスレッド (user32 のウィンドウの表)。無いか壊したなら `None`。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `None`
/// - 後: 生きているウィンドウを作ったスレッド @test(sake::guests wtsnotif::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Wtsapi32>, Hwnd) -> Option<ThreadId>)]
pub(super) fn window_thread(ctx: &Ctx<'_, '_, Wtsapi32>, hwnd: Hwnd) -> Option<ThreadId> {
    ctx.view().user32.window(hwnd.0).map(|window| window.thread)
}
