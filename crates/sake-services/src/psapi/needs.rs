//! psapi がプロセス全体に頼むこと。psapi の処理の関数がプロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ
//!。

use super::Psapi;
use sake::end::End;
use sake::win::ctx::{Capacity, Ctx};
use sake::win::handles::Handle as KernelHandle;
use sake::win::error::WinError;

/// プロセスに読み込まれているモジュールの基底の一覧 ([`sake::win::Windows::module_bases`])。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::module_bases`] の拒むもの
/// - 後: 読み込まれているモジュールの基底 @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表の DLL のページを置く途中で止まる
///
/// 篩型で絞らない: 基底はどの番地でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Psapi>, &str) -> Result<Vec<u32>, End>)]
pub(super) fn module_bases(ctx: &mut Ctx<'_, '_, Psapi>, api: &'static str) -> Result<Vec<u32>, End> {
    let (win, env) = ctx.whole();
    win.module_bases(env, api)
}

/// ハンドル `handle` のプロセスの、`cb` バイトの入れ物に書くメモリの量 ([`sake::win::Windows::process_memory`])。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::process_memory`] の拒むもの
/// - 後: 書くバイト列か、最後のエラー @test(sake::guests procmem::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Psapi>, &str, KernelHandle, Capacity) -> Result<Result<Vec<u8>, WinError>, End>)]
pub(super) fn process_memory(ctx: &mut Ctx<'_, '_, Psapi>, api: &'static str, handle: KernelHandle, cb: Capacity) -> Result<Result<Vec<u8>, WinError>, End> {
    let (win, env) = ctx.whole();
    win.process_memory(env, api, handle, cb)
}
