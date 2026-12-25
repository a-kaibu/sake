//! ws2_32 が他の DLL とプロセス全体に頼むこと。ws2_32 の処理の関数が自分の状態 ([`super::Ws2_32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, heap};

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

/// プロセスのヒープから `size` バイトのブロックを取る (inet_ntoa の入れ物)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさのブロックの先頭 @test(sake::guests netaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Ws2_32>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープの使っているブロック `start` を返す (終わったスレッドの inet_ntoa の入れ物)。
///
/// # 契約
/// - 後: 使っているブロックなら解放した。他はヒープを変えない @test(an_ended_thread_gives_its_text_back)
/// - 変える: kernel32
///
/// 篩型で絞らない: 番地はどの値でも (ブロックでなければ何もしない)
#[flux_rs::spec(fn(&mut Kernel32, u32))]
pub(super) fn heap_free(kernel32: &mut Kernel32, start: u32) {
    heap::free_process_block(kernel32, start);
}
