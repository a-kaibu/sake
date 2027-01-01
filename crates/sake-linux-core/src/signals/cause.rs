//! シグナルの原因。

use crate::posix_timer::Stamp;
use crate::ptrace::Rewritten;
use crate::userns::Global;

/// シグナルの原因 (siginfo に書くもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// プロセスが送った (SI_USER)。
    Sent {
        /// 送ったプロセス。
        process: u32,
        /// 送った利用者。
        user: Global,
    },
    /// プロセスがスレッドを指して送った (SI_TKILL)。
    Directed {
        /// 送ったプロセス。
        process: u32,
        /// 送った利用者。
        user: Global,
    },
    /// カーネルが送った (SI_KERNEL。タイマーの SIGALRM)。
    Kernel,
    /// 追われているスレッドの停止 (ptrace の SIGTRAP)。
    Trapped {
        /// si_code。
        code: u32,
        /// 止まったプロセス。
        process: u32,
        /// 止まったプロセスの利用者。
        user: Global,
    },
    /// 子が終わった (SIGCHLD)。
    Child {
        /// si_code (CLD_EXITED か CLD_KILLED)。
        code: u32,
        /// 子のプロセス。
        process: u32,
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
}
