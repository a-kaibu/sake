//! ws2_32 が他の DLL とプロセス全体に頼むこと。ws2_32 の処理の関数が自分の状態 ([`super::Ws2_32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;

use super::Ws2_32;

/// 呼び出したスレッドの最後のエラー (kernel32 の GetLastError と同じ TEB の欄。WSAGetLastError はこれを返す)。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、スレッド環境を読めなければ `End`
/// - 後: 呼び出したスレッドの最後のエラー @test(sake::guests wsastart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 整数を受け取らず、返す値はどの値でも (TEB から読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>) -> Result<u32, End>)]
pub(super) fn last_error(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<u32, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.last_error(env, thread)
}
