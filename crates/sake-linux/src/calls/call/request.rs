//! システムコールの頼み。

/// 命令がカーネルに求めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 番号。
    pub number: u32,
    /// 引数。32 ビットのプロセスでは、上の半分は 0。
    pub arguments: [u64; 6],
    /// 呼んだスレッドのスタックポインタ。
    pub pointer: u64,
    /// seccomp の濾過の見る命令の番地 (呼び出しの次の命令。vsyscall はその入口)。
    pub counter: u64,
}
