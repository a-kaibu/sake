//! 順番と CPU の呼び出しの引数。

use sake_linux_core::sched_attr::Reading;

/// 順番と CPU の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedulerCall {
    /// getpriority。
    Priority {
        /// 相手の指し方。
        which: u32,
        /// 相手。
        who: u32,
    },
    /// setpriority。
    SetPriority {
        /// 相手の指し方。
        which: u32,
        /// 相手。
        who: u32,
        /// nice 値。
        value: i32,
    },
    /// ioprio_get。
    IoPriority {
        /// 相手の指し方。
        which: u32,
        /// 相手。
        who: u32,
    },
    /// ioprio_set。
    SetIoPriority {
        /// 相手の指し方。
        which: u32,
        /// 相手。
        who: u32,
        /// 優先度の値。
        value: u32,
    },
    /// sched_getattr。
    Attributes(Reading),
    /// sched_setattr。
    SetAttributes {
        /// 相手の番号。0 は呼んだスレッド。
        process: u32,
        /// 構造体の番地。
        at: u64,
        /// 旗。
        flags: u32,
    },
    /// sched_yield。
    Yield,
    /// sched_getaffinity。
    Affinity {
        /// プロセスの番号 (0 は自分)。
        process: u32,
        /// 書く場所のバイト数。
        length: u32,
        /// 書く場所。
        at: u64,
    },
    /// sched_setaffinity。
    SetAffinity {
        /// プロセスの番号 (0 は自分)。
        process: u32,
        /// 集まりのバイト数。
        length: u32,
        /// 集まりの場所。
        at: u64,
    },
}
