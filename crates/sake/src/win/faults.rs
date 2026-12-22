//! 実行器の失敗した読み書きから作る例外。

use sake_cpu::exec::MemFault;

use super::error::{STATUS_ACCESS_VIOLATION, STATUS_GUARD_PAGE_VIOLATION};
use crate::end::{Detail, Exception, Touch, Violation};

/// ゲストのポインタへの読み書きが失敗したときの例外。見張りのページなら STATUS_GUARD_PAGE_VIOLATION
/// (見張りはメモリの借りを返したときに外れている)、他は STATUS_ACCESS_VIOLATION。引数はどちらも触れ方と
/// アドレス (guest/guard.golden の read.page0)。
///
/// # 契約
/// - 後: `eip` で `fault` のアドレスに触れた例外。見張りなら STATUS_GUARD_PAGE_VIOLATION、他は STATUS_ACCESS_VIOLATION @test(sake::guests guard::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, MemFault) -> Exception)]
pub(super) const fn access_violation(eip: u32, fault: MemFault) -> Exception {
    let code = match fault.cause {
        sake_cpu::exec::Cause::Guard => STATUS_GUARD_PAGE_VIOLATION,
        sake_cpu::exec::Cause::NotPresent | sake_cpu::exec::Cause::Protection => STATUS_ACCESS_VIOLATION,
    };
    Exception { code, eip, detail: Detail::Access(Violation { addr: fault.addr, access: touch(fault.access) }) }
}

/// `addr` への `access` のアクセス違反 (`eip` で起きた)。
///
/// # 契約
/// - 後: STATUS_ACCESS_VIOLATION で、触れたアドレスと触れ方を持つ例外
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, u32, Touch) -> Exception)]
pub(super) const fn violation(eip: u32, addr: u32, access: Touch) -> Exception {
    Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(Violation { addr, access }) }
}

/// 実行器の触れ方を、例外の記録の触れ方にする。
///
/// # 契約
/// - 後: 読みは読み、書きは書き、命令の読みは実行
const fn touch(access: sake_cpu::exec::Access) -> Touch {
    match access {
        sake_cpu::exec::Access::Read => Touch::Read,
        sake_cpu::exec::Access::Write => Touch::Write,
        sake_cpu::exec::Access::Execute => Touch::Execute,
    }
}
