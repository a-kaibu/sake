//! スレッド (kernel32 の CreateThread・CreateRemoteThread・CreateRemoteThreadEx)。

use sake::win::portable::CodeAt;
use sake::win::portable::ByteSize;
use sake::win::portable::SecurityIn;
use sake::win::args::{DataLength, Flags};
use kome::Resource;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, ThreadRef};
use sake::win::api::{Api, CURRENT_PROCESS, api, unsupported};
use sake::win::{Reply, state};
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::cases::Kernel32Case;
use sake_kernel32_core::thread::stack::{Asked, reservation};

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "CreateRemoteThread", create_remote_thread),
    api!(Kernel32, "CreateRemoteThreadEx", create_remote_thread_ex),
    api!(Kernel32, "CreateThread", portable create_thread),
];

/// # 契約
/// - 拒む: 測っていないセキュリティ属性なら `End`。ハンドルが尽きれば `Limit`。作ったスレッドの記録が無ければ内部の不変条件の違反
/// - 後: スレッドを (CREATE_SUSPENDED なら止めて) 作ってハンドルを返し、求めれば ID を書く (書けなければスレッドは動いたまま access violation)。決まりの無いフラグは見ない (guest/threadflags.golden)。スタックが利用者の範囲に入らない大きさなら [`reservation`] のエラー、作れなければ ERROR_NOT_ENOUGH_MEMORY で 0 @test(sake::guests threadflags::the_default_host_matches_windows) @test(sake::guests threadstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
/// - 順序: スレッドを作ってからハンドルを作り、その後で ID を書く
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, ByteSize, CodeAt, Va, Flags, Va)) -> Result<Reply, End>)]
fn create_thread(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (security, stack, start, parameter, flags, id_out): (SecurityIn, ByteSize, CodeAt, Va, Flags, Va),
) -> Result<Reply, End> {
    started(ctx, "CreateThread", New { security, stack: DataLength(stack.0), start: start.at(), parameter, flags, id_out })
}

/// `CreateRemoteThread` の受け取るプロセスのハンドルと、残りの引数。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `End`、他は [`started`] の拒むもの
/// - 後: 自分のプロセスのハンドル (疑似ハンドルか OpenProcess のハンドル。権利は問わない、guest/crthread.golden) なら
///   [`started`]、他は ERROR_INVALID_HANDLE で 0 (ID は書かない) @test(sake::guests crthread::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`started`] と同じ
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
/// - 失敗: 変えうる ctx — [`started`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va, Flags, Va)) -> Result<Reply, End>)]
fn create_remote_thread(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (process, security, stack, start, parameter, flags, id_out): (Handle, Va, DataLength, Va, Va, Flags, Va),
) -> Result<Reply, End> {
    started_in(ctx, "CreateRemoteThread", process, New { security: SecurityIn::narrow(security), stack, start, parameter, flags, id_out })
}

/// `CreateRemoteThreadEx(プロセス, …, 旗, 属性の並び, ID)`。
///
/// # 契約
/// - 拒む: 属性の並びは `End` (測っていない)、他は [`started_in`] の拒むもの
/// - 後: [`started_in`] の通り @test(sake::guests crthread::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`started`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va, Flags, Va, Va)) -> Result<Reply, End>)]
fn create_remote_thread_ex(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (process, security, stack, start, parameter, flags, attributes, id_out): (Handle, Va, DataLength, Va, Va, Flags, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "CreateRemoteThreadEx";
    if attributes.get() != 0 {
        return Err(unsupported(API, Kernel32Case::ThreadAttributeList));
    }
    started_in(ctx, API, process, New { security: SecurityIn::narrow(security), stack, start, parameter, flags, id_out })
}

/// 作るスレッドの引数。
struct New {
    security: SecurityIn,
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
/// - 失敗: 変えうる ctx — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
fn started(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, New { security, stack, start, parameter, flags, id_out }: New) -> Result<Reply, End> {
    crate::folders::plain_security(ctx, api, security)?;
    let begin = if flags.0 & CREATE_SUSPENDED == 0 { kome::Start::Ready } else { kome::Start::Suspended };
    let stack = match reservation(ctx.core().stack, Asked::of(stack.0, flags)) {
        Ok(stack) => stack,
        Err(error) => return ctx.fail(error, 0),
    };
    let Ok(id) = needs::spawn(ctx, start, parameter.get(), stack, sake::win::TlsReason::ThreadAttach, begin)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let handle = ctx.parts().1.handles.insert(Object::Thread(ThreadRef { id, access: ThreadRef::ALL_ACCESS })).ok_or(End::Limit(Resource::HostMemory))?;
    needs::records_mut(ctx).open_handle(id).ok_or(state("作ったスレッドの記録が無い"))?;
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
