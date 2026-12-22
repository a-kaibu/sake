//! gdiplus が他の DLL とプロセス全体に頼むこと。gdiplus の処理の関数が自分の状態 ([`super::Gdiplus`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::TlsReason;
use crate::win::ctx::Ctx;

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
