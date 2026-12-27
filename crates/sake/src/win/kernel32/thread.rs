//! スレッド (kernel32 の CreateThread・GetExitCodeThread・GetCurrentThreadId)。

use crate::win::args::{DataLength, Flags};
use kome::Resource;

use crate::win::error::WinError;
use crate::win::handles::{Handle, Object, ThreadRef};
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::{Reply, state};
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::cases::Kernel32Case;
use crate::win::kernel32::priority::{QUERY_ANY, thread_object};
use crate::win::kernel32::settings::{Held, granted};
use crate::win::stack::{Asked, reservation};

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateRemoteThread", create_remote_thread),
    api!(Kernel32, "CreateRemoteThreadEx", create_remote_thread_ex),
    api!(Kernel32, "CreateThread", create_thread),
    api!(Kernel32, "GetExitCodeThread", portable get_exit_code_thread),
];

/// # 契約
/// - 拒む: 測っていないセキュリティ属性なら `End`。ハンドルが尽きれば `Limit`。作ったスレッドの記録が無ければ内部の不変条件の違反
/// - 後: スレッドを (CREATE_SUSPENDED なら止めて) 作ってハンドルを返し、求めれば ID を書く (書けなければスレッドは動いたまま access violation)。決まりの無いフラグは見ない (guest/threadflags.golden)。スタックが利用者の範囲に入らない大きさなら [`reservation`] のエラー、作れなければ ERROR_NOT_ENOUGH_MEMORY で 0 @test(sake::guests threadflags::the_default_host_matches_windows) @test(sake::guests threadstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
/// - 順序: スレッドを作ってからハンドルを作り、その後で ID を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength, Va, Va, Flags, Va)) -> Result<Reply, End>)]
fn create_thread(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (security, stack, start, parameter, flags, id_out): (Va, DataLength, Va, Va, Flags, Va),
) -> Result<Reply, End> {
    started(ctx, "CreateThread", New { security, stack, start, parameter, flags, id_out })
}

/// `CreateRemoteThread` の受け取るプロセスのハンドルと、残りの引数。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `End`、他は [`started`] の拒むもの
/// - 後: 自分のプロセスのハンドル (疑似ハンドルか OpenProcess のハンドル。権利は問わない、guest/crthread.golden) なら
///   [`started`]、他は ERROR_INVALID_HANDLE で 0 (ID は書かない) @test(sake::guests crthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`started`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn started_in(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, process: Handle, new: New) -> Result<Reply, End> {
    if process.0 != CURRENT_PROCESS {
        match ctx.core().handles.get(process) {
            Some(Object::Process(_)) => {}
            Some(Object::ChildProcess(_)) => return Err(unsupported(api, Kernel32Case::ChildProcessSettings)),
            _ => return ctx.fail(WinError::INVALID_HANDLE, 0),
        }
    }
    started(ctx, api, new)
}

/// `CreateRemoteThread(プロセス, …CreateThread の引数)`。
///
/// # 契約
/// - 拒む: [`started_in`] の拒むもの
/// - 後: [`started_in`] の通り @test(sake::guests crthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`started`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va, Flags, Va)) -> Result<Reply, End>)]
fn create_remote_thread(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (process, security, stack, start, parameter, flags, id_out): (Handle, Va, DataLength, Va, Va, Flags, Va),
) -> Result<Reply, End> {
    started_in(ctx, "CreateRemoteThread", process, New { security, stack, start, parameter, flags, id_out })
}

/// `CreateRemoteThreadEx(プロセス, …, 旗, 属性の並び, ID)`。
///
/// # 契約
/// - 拒む: 属性の並びは `End` (測っていない)、他は [`started_in`] の拒むもの
/// - 後: [`started_in`] の通り @test(sake::guests crthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`started`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va, Flags, Va, Va)) -> Result<Reply, End>)]
fn create_remote_thread_ex(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (process, security, stack, start, parameter, flags, attributes, id_out): (Handle, Va, DataLength, Va, Va, Flags, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "CreateRemoteThreadEx";
    if attributes.get() != 0 {
        return Err(unsupported(API, Kernel32Case::ThreadAttributeList));
    }
    started_in(ctx, API, process, New { security, stack, start, parameter, flags, id_out })
}

/// 作るスレッドの引数。
struct New {
    security: Va,
    stack: DataLength,
    start: Va,
    parameter: Va,
    flags: Flags,
    id_out: Va,
}

/// スレッドを作ってハンドルを返す。
///
/// # 契約
/// - 拒む: 測っていないセキュリティ属性なら `End`。ハンドルが尽きれば `Limit`。作ったスレッドの記録が無ければ内部の不変条件の違反
/// - 後: [`create_thread`] の答え @test(sake::guests threadflags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn started(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, New { security, stack, start, parameter, flags, id_out }: New) -> Result<Reply, End> {
    super::folders::security::plain_security(ctx, api, security.get())?;
    let begin = if flags.0 & CREATE_SUSPENDED == 0 { kome::Start::Ready } else { kome::Start::Suspended };
    let stack = match reservation(ctx.core().stack, Asked::of(stack.0, flags.0)) {
        Ok(stack) => stack,
        Err(error) => return ctx.fail(error, 0),
    };
    let Ok(id) = needs::spawn(ctx, start, parameter.get(), stack, crate::win::TlsReason::ThreadAttach, begin)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let handle = ctx.parts().1.handles.insert(Object::Thread(ThreadRef { id, access: ThreadRef::ALL_ACCESS })).ok_or(End::Limit(Resource::HostMemory))?;
    ctx.parts().1.records.open_handle(id).ok_or(state("作ったスレッドの記録が無い"))?;
    if id_out.get() != 0 {
        // ID は作成の後に呼び出し元のスレッドの中で書く。書けなければ、スレッドは動いたまま例外になる。
        if let Err(reply) = ctx.write_or_raise(id_out, &id.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(handle.0))
}

/// CreateThread の CREATE_SUSPENDED。
pub(super) const CREATE_SUSPENDED: u32 = 0x4;

/// # 契約
/// - 拒む: 疑似ハンドルなら `End`。スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: 終了コード (まだ動いていれば STILL_ACTIVE。子のプロセスのスレッドはプロセスの終わりで終えればプロセスの終了コード、guest/childproc.golden の exitthread.after) を書いて TRUE。書けなければ access violation。スレッドでなければ ERROR_INVALID_HANDLE、問う権利 ([`QUERY_ANY`]) が無ければ ERROR_ACCESS_DENIED で FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_exit_code_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, code_out): (Handle, Va)) -> Result<Reply, End> {
    const API: &str = "GetExitCodeThread";
    pseudo(API, handle.0)?;
    let object = ctx.core().handles.get(handle);
    if let Some(Object::ChildThread(child)) = object {
        let code = super::child::reported_exit_code(ctx.main_thread_exit_code(child.process)?);
        return write_exit_code(ctx, code_out.get(), code);
    }
    let Some(thread) = thread_object(object).map_err(|case| unsupported(API, case))? else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    if let Err(error) = granted(Held(thread.access), QUERY_ANY) {
        return ctx.fail(error, FALSE);
    }
    let code = super::child::reported_exit_code(ctx.core().records.code(thread.id).or(Err(state("スレッドのハンドルに記録が無い")))?);
    write_exit_code(ctx, code_out.get(), code)
}

/// 終了コード `code` を出力先 `code_out` へ書いて TRUE (GetExitCodeThread・GetExitCodeProcess)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書けたら TRUE、書けなければ access violation @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Reply, End>)]
pub(super) fn write_exit_code(ctx: &mut Ctx<'_, '_, Kernel32>, code_out: u32, code: u32) -> Result<Reply, End> {
    // 問い合わせの結果は、呼び出し元のスレッドの中で出力先へ写す。
    if let Err(reply) = ctx.write_or_raise(Va::new(code_out), &code.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}
