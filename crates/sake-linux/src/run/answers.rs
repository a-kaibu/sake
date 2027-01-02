//! 終わり方と失敗を、親とレジスタと実行の終わりへ伝える形にする。

use sake_core::host::StorageError;

use crate::end::{End, state};
use crate::errno::Errno;
use crate::signals::{Cause, ProcessSignals, Queue, Sent, Signals};
use sake_linux_core::schedule::Exit;

use crate::end::Signal;

/// 子が止まったか続いたことの SIGCHLD を、`signals` が望めば残す。
pub(super) fn hear(handlers: &mut ProcessSignals, signals: &mut Signals, cause: Cause) {
    if handlers.hears_stops() {
        // (SIGCHLD の既定は無視なので、送って終わることは無い)
        match signals.send(handlers, Signal::CHILD, cause, Queue::Process) {
            Sent::Ends | Sent::Passed | Sent::Full => {}
        }
    }
}

/// 親に伝わる終わり方。
///
/// # 契約
/// - 拒む: プロセスの終わりでなければ内部の状態の誤り
/// - 後: 終了コードかシグナル @test(processes_behave_like_linux)
pub(super) const fn exit(end: &End) -> Result<Exit, End> {
    match end {
        End::Exited(code) => Ok(Exit::Code(*code)),
        End::Signaled(signal) => Ok(Exit::Signal(*signal)),
        End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_) => Err(state("プロセスの終わりでない終わり方")),
    }
}

/// レジスタへ戻す、失敗の答え。
pub(crate) fn failure(errno: Errno) -> u64 {
    u64::from(errno.number()).wrapping_neg()
}

/// ゲストへ返す答えの無い所 (プログラムを置く、作った内容を置く、プロセスを写し終える) で、ファイルの操作が失敗した理由。
///
/// # 契約
/// - 後: 置き場所の失敗 (空きの不足と入出力) はホストの失敗。他は内部の状態の誤り @test(sake-linux::dst cat)
pub(crate) const fn broken(failure: sake_files::Failure) -> End {
    use sake_files::{Failure, Refusal};
    match failure {
        Failure::Refused(Refusal::Io | Refusal::NoSpace) => End::Host(StorageError::Failed),
        Failure::Broken(what) => state(what),
        Failure::Refused(_) | Failure::Unmeasured(_) | Failure::Unnamed(_) => state("プロセスのファイル"),
    }
}
