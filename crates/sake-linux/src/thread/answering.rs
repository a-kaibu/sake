//! 追う側への知らせを残した呼び出しと、スレッドの終わり。

use crate::end::{End, Signal};

/// 追う側への知らせの後で戻す、呼び出しの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Answering {
    /// 戻す値。vfork では子の番号。
    pub(crate) value: u64,
    /// vfork の子がメモリを手放すのを、まだ待っているなら、その子の始めの名前空間の番号。
    pub(crate) vfork: Option<u32>,
    /// 呼び出しの空間は、まだ止まっている。
    pub(crate) suspended: bool,
}

/// スレッドかプロセスの終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Departure {
    /// 終了コード。
    Exited(u8),
    /// シグナル。
    Signaled(Signal),
}

impl Departure {
    /// 実行の終わり方。
    pub(crate) const fn end(self) -> End {
        match self {
            Departure::Exited(code) => End::Exited(code),
            Departure::Signaled(signal) => End::Signaled(signal),
        }
    }
}

/// 終わりの知らせ (PTRACE_EVENT_EXIT) のために、終わりを待たせているスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Parting {
    pub(crate) departure: Departure,
    /// プロセスの全てのスレッドが終わる。
    pub(crate) group: bool,
}
