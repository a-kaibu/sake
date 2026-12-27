//! プロセスとスレッドを外から終わらせる関数 (kernel32 の `TerminateProcess`・`TerminateThread`)。
//!
//! 終わるプロセスのスレッドは DLL の初期化の関数にも TLS の関数にも何も知らせずに終わる (`ExitProcess` との違い。Windows 実機
//! guest/termproc.golden の self.detach と leave.detach)。

use sake::win::kernel32::needs;
use sake::win::args::ExitNumber;
use sake::win::handles::Handle;
use kome::ExitCode;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::priority::{Aimed, aimed};
use sake::win::kernel32::whom::{Right, Target, target_of};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "TerminateProcess", portable terminate_process),
    api!(Kernel32, "TerminateThread", portable terminate_thread),
];

/// # 契約
/// - 拒む: [`target_of`] の拒むハンドル、または終わらせる途中の失敗なら `End`
/// - 後: 自分のプロセスなら、何も知らせずに `code` で終えて戻らない。動いている子のプロセスなら `code` で終わらせて TRUE で、最後のエラーを変えない。終わった子は ERROR_ACCESS_DENIED で FALSE (終了コードは変わらない)、他は [`target_of`] のエラーで FALSE @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 終わらせる途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, ExitNumber)) -> Result<Reply, End>)]
fn terminate_process(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, code): (Handle, ExitNumber)) -> Result<Reply, End> {
    let found = target_of(ctx, "TerminateProcess", handle.0, Right::Terminate)?;
    let code = ExitCode::new(u64::from(code.0));
    match found {
        Ok(Target::Own) => {
            let process = ctx.process();
            ctx.env().kernel.exit_process(process, code)?;
            Ok(Reply::Ended)
        }
        Ok(Target::Child(child)) => {
            if ctx.process_exit_code(child)?.is_some() {
                return ctx.fail(WinError::ACCESS_DENIED, FALSE);
            }
            ctx.env().kernel.exit_process(child, code)?;
            Ok(Reply::Return(TRUE))
        }
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// THREAD_TERMINATE (TerminateThread が要る権利)。
const TERMINATE: u32 = 0x0001;

/// `TerminateThread(スレッド, 終了コード)`。
///
/// 終わるスレッドは DLL の初期化の関数にも TLS にも FLS の後始末の関数にも何も知らせない。持っていたミューテックスは
/// 放棄され、クリティカルセクションは持たれたまま残る (guest/termthread.golden の holding)。
///
/// # 契約
/// - 拒む: THREAD_TERMINATE の無いハンドル、現在のプロセスの疑似ハンドルとレジストリのキーなどのハンドル、最後のスレッドである自分 (どれも Windows で測っていない) は `Unsupported`
/// - 後: 動いているスレッドは `code` で終わらせて TRUE (自分なら戻らない)。終わったスレッドは何もせず TRUE (終了コードは変わらない)。どちらも最後のエラーを変えない。スレッドでないハンドル (閉じたもの・NULL を含む) は ERROR_INVALID_HANDLE で FALSE @test(sake::guests termthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 終わらせる途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, ExitNumber)) -> Result<Reply, End>)]
fn terminate_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, code): (Handle, ExitNumber)) -> Result<Reply, End> {
    const API: &str = "TerminateThread";
    let thread = match aimed(ctx, API, handle, TERMINATE)? {
        Aimed::Live(thread) => thread,
        Aimed::Exited => return Ok(Reply::Return(TRUE)),
        Aimed::Forbidden => return Err(unsupported(API, Kernel32Case::TerminateWithoutRight)),
        Aimed::NotThread => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    let own = thread == ctx.thread();
    if own && needs::thread_count(ctx) <= 1 {
        return Err(unsupported(API, Kernel32Case::TerminateLastThread));
    }
    ctx.env().kernel.terminate_thread(thread, ExitCode::new(u64::from(code.0)))?;
    Ok(if own { Reply::Ended } else { Reply::Return(TRUE) })
}
