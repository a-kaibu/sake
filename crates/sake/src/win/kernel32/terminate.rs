//! プロセスを外から終わらせる関数 (kernel32 の `TerminateProcess`)。
//!
//! 終わるプロセスのスレッドは DLL の初期化の関数にも TLS の関数にも何も知らせずに終わる (`ExitProcess` との違い。Windows 実機
//! guest/termproc.golden の self.detach と leave.detach)。

use crate::win::args::ExitNumber;
use crate::win::handles::Handle;
use kome::ExitCode;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::whom::{Right, Target, target_of};

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "TerminateProcess", typed terminate_process),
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
