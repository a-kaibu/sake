//! ゲストの中で起きる例外。

#[cfg(test)]
mod tests;

use sake_isa::{Access, Cause, MemFault};
use sake_save::Save;

use crate::error::{STATUS_ACCESS_VIOLATION, STATUS_GUARD_PAGE_VIOLATION};

/// ゲストの中で起きた、処理されなかった例外。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Exception {
    /// 例外の番号 (NTSTATUS)。
    pub code: u32,
    /// 例外が起きた命令のアドレス。
    pub eip: u32,
    /// 例外の記録の引数に載る中身。
    pub detail: Detail,
}

/// 例外の記録の引数に載る中身 (例外の種類ごとに決まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Detail {
    /// 引数で表す中身が無い。
    Plain,
    /// アクセス違反の、触れようとしたアドレスと触れ方 (引数の二つ)。整列していない 16 バイトの読み書きと
    /// MXCSR の予約のビットへの書き込み (#GP) は、アドレス 0xFFFFFFFF の読み (guest/sse.golden)。
    Access(Violation),
    /// SSE の例外 (#XM) の、例外の時の MXCSR (引数の二つ: 0 と MXCSR、guest/sse.golden)。
    Simd {
        /// 例外の時の MXCSR (起きた例外のフラグを立てた値)。
        mxcsr: u32,
    },
}

/// アクセス違反の中身 (例外の記録の引数の二つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Violation {
    /// 触れようとしたアドレス。
    pub addr: u32,
    /// 触れ方。
    pub access: Touch,
}

/// アクセス違反の触れ方 (例外の記録の最初の引数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Touch {
    /// 読み。
    Read,
    /// 書き。
    Write,
    /// 命令の読み (実行)。
    Execute,
}

/// ゲストのポインタへの読み書きが失敗したときの例外。見張りのページなら STATUS_GUARD_PAGE_VIOLATION
/// (見張りはメモリの借りを返したときに外れている)、他は STATUS_ACCESS_VIOLATION。引数はどちらも触れ方と
/// アドレス (guest/guard.golden の read.page0)。
///
/// # 契約
/// - 後: `eip` で `fault` のアドレスに触れた例外。見張りなら STATUS_GUARD_PAGE_VIOLATION、他は STATUS_ACCESS_VIOLATION @test(sake::guests guard::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
#[must_use]
pub const fn access_violation(eip: u32, fault: MemFault) -> Exception {
    let code = match fault.cause {
        Cause::Guard => STATUS_GUARD_PAGE_VIOLATION,
        Cause::NotPresent | Cause::Protection => STATUS_ACCESS_VIOLATION,
    };
    Exception { code, eip, detail: Detail::Access(Violation { addr: fault.addr, access: touch(fault.access) }) }
}

/// アクセス違反 `touched` (`eip` で起きた)。
#[must_use]
pub const fn violation(eip: u32, touched: Violation) -> Exception {
    Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(touched) }
}

/// 実行器の触れ方を、例外の記録の触れ方にする。
const fn touch(access: Access) -> Touch {
    match access {
        Access::Read => Touch::Read,
        Access::Write => Touch::Write,
        Access::Execute => Touch::Execute,
    }
}
