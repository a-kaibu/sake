//! ws2_32 が他の DLL とプロセス全体に頼むこと。ws2_32 の処理の関数が自分の状態 ([`super::Ws2_32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::end::End;
use sake::win::ctx::Ctx;

use super::Ws2_32;

/// 呼び出したスレッドの最後のエラーの欄へ、ゲストの渡した番号 `number` をそのまま書く (WSASetLastError)。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、スレッド環境へ書けなければ `End`
/// - 後: 呼び出したスレッドの最後のエラーは `number` @test(sake::guests netaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (ゲストの値を写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, u32) -> Result<(), End>)]
pub(super) fn set_error_number(ctx: &mut Ctx<'_, '_, Ws2_32>, number: u32) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.keep_guest_error(env, thread, number)
}
