//! ゲストの命令とポインタのアクセスの失敗を、例外にして配る。

use kome::ThreadId;
use sake_cpu::exec::MemFault;

use super::{Env, Windows};
use super::env::Repair;
use crate::end::End;

pub use sake_winapi::exception::{access_violation, violation};

impl Windows {
    /// 実行器がゲストの命令のアクセスで止まったときの例外を配る。見張りのページなら、そのページの見張りを
    /// 外してから配る (例外を受けたハンドラが同じ命令から続けると元の権限で通る。guest/guard.golden の
    /// read.page0・read.page0_again)。kome が書き込み時の複製で止めた (`kome_fault`) なら、例外を配らずにページを
    /// このプロセスだけの実体へ写し、まだ置いていない関数の入口のページなら置いて、同じ命令から続ける
    /// (guest/filemap.golden の view.copy.after、guest/apistub.golden)。
    ///
    /// # 契約
    /// - 拒む: 見張りを外せないか、ページを写せないか置けないか、配れなければ `End`
    /// - 後: [`Repair::of`] の直せるアクセスなら直して同じ命令から続ける @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests apistub::the_default_host_matches_windows)。見張りなら外して STATUS_GUARD_PAGE_VIOLATION、他は STATUS_ACCESS_VIOLATION を `eip` で配った @test(sake::guests guard::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 見張りを外すかページを直した後で配る途中で止まる @test(sake::guests guard::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, MemFault, Option<kome::MemFault>) -> Result<(), End>)]
    pub fn raise_fault(&mut self, env: &mut Env<'_>, thread: ThreadId, eip: u32, fault: MemFault, kome_fault: Option<kome::MemFault>) -> Result<(), End> {
        if let Some(repair) = kome_fault.and_then(Repair::of) {
            env.repair(self.core.process, repair)?;
            env.kernel.continue_thread(thread)?;
            return Ok(());
        }
        match fault.cause {
            sake_cpu::exec::Cause::Guard => env.unguard(self.core.process, kome::GuestAddr::new(u64::from(fault.addr)))?,
            sake_cpu::exec::Cause::NotPresent | sake_cpu::exec::Cause::Protection => {}
        }
        self.raise(env, thread, access_violation(eip, fault))
    }
}
