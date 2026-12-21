//! スレッドを終えること (kernel32 の `ExitThread`)。
//!
//! Windows と同じく、知らせる関数 (DLL の初期化の関数と TLS の関数) を DLL_THREAD_DETACH で呼んでから
//! スレッドを終える。プロセスの最後のスレッドなら、ExitProcess と同じくプロセスを終える
//! (guest/threadexit.golden)。

use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, dynamic};
use crate::win::kernel32::needs;

/// スレッドを終える関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "ExitThread", exit_thread),
    api!(Kernel32, "FreeLibraryAndExitThread", free_library_and_exit_thread),
];

/// 呼んだスレッドを `code` で終える。
///
/// # 契約
/// - 拒む: 知らせる関数の表を読めないか、カーネルがスレッドかプロセスを終えられなければ失敗
/// - 後: 他にスレッドがあれば呼んだスレッドだけを終え、無ければプロセスを `code` で終える。どちらも呼び出し元へは戻らない @test(sake::guests threadexit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 他のスレッドを終えた後か、知らせる関数を探した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn exit_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (code,): (u32,)) -> Result<Reply, End> {
    if ctx.core().threads.len() <= 1 {
        return needs::exit_process(ctx, ctx.thread(), code);
    }
    needs::end_thread(ctx, ctx.thread(), code)
}

/// モジュールを放してから、呼んだスレッドを `code` で終える (UCRT の `_endthreadex`)。
///
/// # 契約
/// - 拒む: 測っていないクラスだけの DLL の手放し ([`dynamic::release`]) か、[`exit_thread`] の拒むもの
/// - 後: 読み込んだモジュールなら読み込んだ数を一つ減らし (読み込んでいないハンドルと NULL は無視する)、ExitThread と同じく終える @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — モジュールを放した後か、スレッドを終える途中で止まる
/// - 順序: モジュールを放してからスレッドを終える
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn free_library_and_exit_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (module, code): (u32, u32)) -> Result<Reply, End> {
    let _found = dynamic::release(ctx, "FreeLibraryAndExitThread", module)?;
    exit_thread(ctx, (code,))
}
