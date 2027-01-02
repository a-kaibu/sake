//! シグナルの原因。

use crate::pidns::Shown;
use crate::posix_timer::Stamp;
use crate::ptrace::Rewritten;
use crate::userns::Global;

/// シグナルの原因 (siginfo に書くもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// プロセスが送った (SI_USER)。
    Sent {
        /// 送ったプロセス。受ける側の名前空間の番号。
        process: Shown,
        /// 送った利用者。
        user: Global,
    },
    /// プロセスがスレッドを指して送った (SI_TKILL)。
    Directed {
        /// 送ったプロセス。受ける側の名前空間の番号。
        process: Shown,
        /// 送った利用者。
        user: Global,
    },
    /// カーネルが送った (SI_KERNEL。タイマーの SIGALRM)。
    Kernel,
    /// 追われているスレッドの停止 (ptrace の SIGTRAP)。
    Trapped {
        /// si_code。
        code: u32,
        /// 止まったプロセス。受ける側の名前空間の番号。
        process: Shown,
        /// 止まったプロセスの利用者。
        user: Global,
    },
    /// 子が終わった (SIGCHLD)。
    Child {
        /// si_code (CLD_EXITED か CLD_KILLED)。
        code: u32,
        /// 子のプロセス。受ける側の名前空間の番号。
        process: Shown,
        /// 子の利用者。
        user: Global,
        /// 終了コードか、終わらせたシグナルの番号。
        status: u32,
        /// 子が利用者の命令に使った時間 (clock_t の刻み)。
        ticks: u32,
    },
    /// 命令の失敗。
    Fault {
        /// si_code。
        code: u32,
        /// si_addr。
        address: u64,
    },
    /// seccomp の濾過が呼び出しを捕らえた (SYS_SECCOMP の SIGSYS)。
    Syscall {
        /// si_errno (濾過の返した値)。
        data: u16,
        /// si_call_addr (呼び出しの次の命令)。
        address: u64,
        /// si_syscall。
        number: u32,
        /// si_arch。
        architecture: u32,
    },
    /// 追う側が PTRACE_SETSIGINFO で書き換えたもの。
    Rewritten {
        /// 書いた内容。
        info: Rewritten,
        /// 命令の例外を書き換えたか。配る枠の CPU の状態は例外のまま。
        instruction: bool,
    },
    /// POSIX のタイマーが鳴った (SI_TIMER)。
    Timer {
        /// タイマーと掛け直し。
        stamp: Stamp,
        /// si_value。
        value: u64,
        /// si_overrun。配るときに数える。
        overrun: u32,
    },
    /// `O_ASYNC` の開いたものの用意ができた (`F_SETSIG` を指した知らせ。SI_SIGIO の POLL_*)。
    Ready {
        /// si_code (POLL_IN か POLL_OUT)。
        code: u32,
        /// si_band (起きたことの旗)。
        band: u32,
        /// si_fd。
        fd: i32,
    },
}

impl Cause {
    /// siginfo の si_errno。
    ///
    /// # 契約
    /// - 後: seccomp の濾過の返した値。他の原因は 0 @test(sake-linux-core seccomp::tests::forced_signals_are_always_due)
    #[must_use]
    pub const fn errno(self) -> u16 {
        match self {
            Cause::Syscall { data, .. } => data,
            Cause::Sent { .. } | Cause::Directed { .. } | Cause::Kernel | Cause::Trapped { .. } | Cause::Child { .. } | Cause::Fault { .. } | Cause::Rewritten { .. } | Cause::Timer { .. } | Cause::Ready { .. } => 0,
        }
    }
}
