//! スレッドの記録の借り方。

use super::*;

/// 消えたスレッドの記録の終了の資源 (`last`) を、プロセスが生きていれば手放す。
///
/// # 契約
/// - 前: `last` は [`records::Records`] が記録を消したときに返した資源 @caller
/// - 拒む: 終了の資源を手放せなければ `End`
/// - 後: `last` があってプロセスが生きていれば、それを手放す @test(sake::guests threadexit::the_default_host_matches_windows)
pub fn release_exit(ctx: &mut Ctx<'_, '_, Kernel32>, last: Option<ObjectId>) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release_exit(env, last)
}

/// 番号 `id` のスレッドが、休んでいるプロセスに動いているか。
///
/// # 契約
/// - 後: 他の、終わっていないプロセスに番号 `id` のスレッドがあれば真 @test(sake::guests procthr::the_default_host_matches_windows)
#[must_use]
pub fn foreign_thread(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> bool {
    ctx.view().foreign_thread(id)
}

/// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
///
/// # 契約
/// - 後: [`crate::win::Windows::charge`] で付けた時間の和 @test(sake::cputime computing_threads_are_charged_the_cpu_time)
#[must_use]
pub const fn busy_nanos(ctx: &Ctx<'_, '_, Kernel32>) -> u64 {
    ctx.view().busy_nanos()
}

/// 終わっていないプロセスの、プロセス ID の順の一覧。
///
/// # 契約
/// - 後: 終わっていないプロセスを一つずつ、プロセス ID の順に @test(sake::guests childsnap::the_default_host_matches_windows)
#[must_use]
pub fn running_processes<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> Vec<super::super::process::Member<'a>> {
    ctx.view().running_processes()
}

/// ExitProcess: Windows と同じく、他のスレッドを終わらせてから、DLL の初期化の関数と TLS の関数を
/// DLL_PROCESS_DETACH で呼び、`code` で終わる。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &mut Requests, u32) -> Result<Reply, End>)]
pub fn exit_process(ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, code: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    requests.exit_process(ctx.whole(), thread, code)
}

/// スレッド `thread` の TLS の追加の欄を取り、スレッド環境から指す。取れなければ `Err(資源)`。
pub fn expand_slots(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<Result<(), Resource>, End> {
    let (win, env) = ctx.whole();
    win.expand_slots(env, thread)
}

/// スレッド `thread` の TLS の番号 `index` の値を 0 にする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, u32) -> Result<(), End>)]
pub fn clear_slot(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, index: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.clear_slot(env, thread, index)
}

/// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。実行ファイルに
/// TLS があれば、スレッドの TLS の内容を置く。知らせる関数 ([`crate::win::Windows::notices`]) があれば、
/// スレッドは知らせの入口から始まり、関数を `reason` で呼んでから `start` へ移る。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32, PageLen, TlsReason, Start) -> Result<Result<u32, Resource>, End>)]
pub fn spawn(ctx: &mut Ctx<'_, '_, Kernel32>, start: Va, parameter: u32, stack: PageLen, reason: TlsReason, begin: Start) -> Result<Result<u32, Resource>, End> {
    let (win, env) = ctx.whole();
    if win.is_wide() { win.spawn_wide(env, (start, Va::new(parameter)), stack, begin) } else { win.spawn(env, start, parameter, stack, reason, begin) }
}

/// 呼んだスレッドを `code` で終える。知らせる関数があれば DLL_THREAD_DETACH で呼んでから終わる。
///
/// # 契約
/// - 拒む: 知らせる関数の表を読めないか、カーネルがスレッドを終えられなければ失敗
/// - 後: 知らせる関数が無ければスレッドは終わり `Reply::Ended`。あれば最初の関数を呼ぶ `Reply::Call` (呼び終えたら終わる) @test(sake::guests tls::the_default_host_matches_windows) @test(sake::guests threadexit::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 知らせる関数の表を読んだ後で、スレッドを終えられずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &mut Requests, u32) -> Result<Reply, End>)]
pub fn end_thread(ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, code: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    requests.end_thread(ctx.whole(), thread, code)
}

/// 呼んだスレッドの番号。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの番号 @test(sake::guests dupself::the_default_host_matches_windows)
pub fn current_thread_id(ctx: &Ctx<'_, '_, Kernel32>) -> Result<u32, End> {
    ctx.core().threads.get(&ctx.thread()).map(|thread| thread.id).ok_or(state("呼んだスレッドの状態が無い"))
}

/// 終わっていないスレッドの数。
///
/// # 契約
/// - 後: このプロセスのスレッドの数 @test(sake::guests termthread::the_default_host_matches_windows)
#[must_use]
pub fn thread_count(ctx: &Ctx<'_, '_, Kernel32>) -> usize {
    ctx.core().threads.len()
}

/// 止まっているスレッド `thread` の、デバッガから見えるレジスタ。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 止まった所のレジスタ @test(sake::guests suspend::the_default_host_matches_windows)
pub fn seen_registers(ctx: &Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<sake_cpu::Cpu, End> {
    ctx.core().threads.get(&thread).map(ThreadState::seen).ok_or(state("スレッドの状態が無い"))
}

/// プロセスの時刻と使った時間。
///
/// # 契約
/// - 後: このプロセスの記録の時間 @test(sake::guests procthr::the_default_host_matches_windows)
#[must_use]
pub const fn process_life(ctx: &Ctx<'_, '_, Kernel32>) -> Lifespan {
    ctx.core().records.process_life()
}

/// 番号 `id` のスレッドの時刻と使った時間。
///
/// # 契約
/// - 後: スレッドの記録の時間。記録が無ければ `None` @test(sake::guests procthr::the_default_host_matches_windows)
#[must_use]
pub fn thread_life(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> Option<Lifespan> {
    ctx.core().records.life(id)
}

/// 番号 `id` のスレッドの説明。
///
/// # 契約
/// - 後: 最後に [`describe_thread`] で置いた説明。記録が無ければ `None` @test(sake::guests threadname::the_default_host_matches_windows)
#[must_use]
pub fn thread_description<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, id: u32) -> Option<&'a [u16]> {
    ctx.core().records.description(id)
}

/// 番号 `id` のスレッドの説明を `units` にする。
///
/// # 契約
/// - 拒む: 記録が無ければ `None`
/// - 後: 説明は `units` @test(sake::guests threadname::the_default_host_matches_windows)
pub fn describe_thread(ctx: &mut Ctx<'_, '_, Kernel32>, id: u32, units: Vec<u16>) -> Option<()> {
    ctx.parts().1.records.describe(id, units)
}

/// 番号 `id` のスレッドを指すハンドルを一つ数える。
///
/// # 契約
/// - 拒む: 記録が無ければ `None`
/// - 後: 指すハンドルの数が一つ増える @test(sake::guests dupself::the_default_host_matches_windows)
pub fn count_thread_handle(ctx: &mut Ctx<'_, '_, Kernel32>, id: u32) -> Option<()> {
    ctx.parts().1.records.open_handle(id)
}

/// スレッド `thread` の番号。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: そのスレッドの番号 @test(sake::guests idealproc::the_default_host_matches_windows)
pub fn id_of<D: DllState>(ctx: &Ctx<'_, '_, D>, thread: ThreadId) -> Result<u32, End> {
    ctx.core().threads.get(&thread).map(|state| state.id).ok_or(state("スレッドの状態が無い"))
}

/// 番号 `id` のスレッドが、このプロセスで終わっていないか。
///
/// # 契約
/// - 後: このプロセスの終わっていないスレッドの番号なら真 @test(sake::guests procthr::the_default_host_matches_windows)
#[must_use]
pub fn own_thread(ctx: &Ctx<'_, '_, Kernel32>, id: u32) -> bool {
    ctx.core().threads.values().any(|thread| thread.id == id)
}

/// 終わっていないスレッドの全て。
///
/// # 契約
/// - 後: このプロセスのスレッド @test(sake::guests tls::the_default_host_matches_windows)
#[must_use]
pub fn threads(ctx: &Ctx<'_, '_, Kernel32>) -> Vec<ThreadId> {
    ctx.core().threads.keys().copied().collect()
}

/// 呼んだスレッドのスレッド環境の番地。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの TEB の番地 @test(sake::guests fiber::the_default_host_matches_windows)
pub fn teb(ctx: &Ctx<'_, '_, Kernel32>) -> Result<Va, End> {
    ctx.core().threads.get(&ctx.thread()).map(|state| state.teb).ok_or(state("スレッドの状態が無い"))
}

/// まだ走っていないスレッド `thread` を、積まれた手続きを先に呼ぶ入口から始める。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 走り始めていなければ入口から始まる @test(sake::guests apcwait::the_default_host_matches_windows)
pub fn begin_at_gate(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<(), End> {
    ctx.parts().1.threads.get_mut(&thread).ok_or(state("手続きを積むスレッドの状態が無い"))?.begin_at_gate();
    Ok(())
}

/// スレッドの記録。
#[must_use]
pub const fn records<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a crate::win::records::Records<ThreadId, ObjectId> {
    &ctx.core().records
}

/// 書き換えるスレッドの記録。
pub fn records_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut crate::win::records::Records<ThreadId, ObjectId> {
    &mut ctx.parts().1.records
}
