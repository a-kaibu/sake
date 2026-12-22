//! スレッド (kernel32 の CreateThread・GetExitCodeThread・GetCurrentThreadId)。

use crate::win::cases::Kernel32Case;
use kome::Resource;

use crate::win::error::WinError;
use crate::win::handles::{Handle, Object, ThreadRef};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::{Reply, state};
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::priority::QUERY_ANY;
use crate::win::kernel32::settings::granted;
use crate::win::stack::{Asked, reservation};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreateThread", create_thread),
    api!(Kernel32, "GetExitCodeThread", get_exit_code_thread),
];

/// # 契約
/// - 拒む: 測っていないセキュリティ属性なら `End`。ハンドルが尽きれば `Limit`。作ったスレッドの記録が無ければ内部の不変条件の違反
/// - 後: スレッドを (CREATE_SUSPENDED なら止めて) 作ってハンドルを返し、求めれば ID を書く (書けなければスレッドは動いたまま access violation)。決まりの無いフラグは見ない (guest/threadflags.golden)。スタックが利用者の範囲に入らない大きさなら [`reservation`] のエラー、作れなければ ERROR_NOT_ENOUGH_MEMORY で 0 @test(sake::guests threadflags::the_default_host_matches_windows) @test(sake::guests threadstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
/// - 順序: スレッドを作ってからハンドルを作り、その後で ID を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [u32; 6]) -> Result<Reply, End>)]
fn create_thread(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    [security, stack, start, parameter, flags, id_out]: [u32; 6],
) -> Result<Reply, End> {
    const API: &str = "CreateThread";
    super::folders::security::plain_security(ctx, API, security)?;
    let begin = if flags & CREATE_SUSPENDED == 0 { kome::Start::Ready } else { kome::Start::Suspended };
    let stack = match reservation(ctx.core().stack, Asked::of(stack, flags)) {
        Ok(stack) => stack,
        Err(error) => return ctx.fail(error, 0),
    };
    let Ok(id) = needs::spawn(ctx, Va::new(start), parameter, stack, crate::win::TlsReason::ThreadAttach, begin)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let handle = ctx.parts().1.handles.insert(Object::Thread(ThreadRef { id, access: ThreadRef::ALL_ACCESS })).ok_or(End::Limit(Resource::HostMemory))?;
    ctx.parts().1.records.open_handle(id).ok_or(state("作ったスレッドの記録が無い"))?;
    if id_out != 0 {
        // ID は作成の後に呼び出し元のスレッドの中で書く。書けなければ、スレッドは動いたまま例外になる。
        if let Err(reply) = ctx.write_or_raise(Va::new(id_out), &id.to_le_bytes())? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_exit_code_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, code_out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetExitCodeThread";
    pseudo(API, handle)?;
    let id = match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Thread(thread)) => match granted(thread.access, QUERY_ANY) {
            Ok(()) => thread.id,
            Err(error) => return ctx.fail(error, FALSE),
        },
        Some(Object::ChildThread(child)) => {
            let code = super::child::reported_exit_code(ctx.main_thread_exit_code(child.process)?);
            return write_exit_code(ctx, code_out, code);
        }
        Some(Object::Key(_)) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Event(_) | Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => {
            return ctx.fail(WinError::INVALID_HANDLE, FALSE);
        }
    };
    let code = super::child::reported_exit_code(ctx.core().records.code(id).or(Err(state("スレッドのハンドルに記録が無い")))?);
    write_exit_code(ctx, code_out, code)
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
