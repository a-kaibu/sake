//! スレッドの記録に付ける操作。

use super::*;

impl ThreadState {
    /// GetThreadContext に見せるレジスタ。
    ///
    /// Windows のスレッドはシステムの入口 (EAX が開始関数、EBX が引数、EFLAGS が始めの値) から始まる。sake は知らせる関数の無い
    /// スレッドを開始関数から直に始めるので、始めの状態のままのスレッドは、同じ役の知らせの入口にいるものとして見せる。
    ///
    /// # 契約
    /// - 後: 開始関数の始めで EAX も開始関数を指し、ESP がスタックの底のままなら、EIP が知らせの入口で EFLAGS が始めの値、他は今のレジスタ @test(sake::guests suspend::the_default_host_matches_windows)
    pub(in crate::win) fn seen(&self) -> Cpu {
        let mut cpu = self.cpu;
        if self.fresh() {
            cpu.eip = Windows::attach_gate();
        }
        if cpu.eip == Windows::attach_gate() {
            cpu.flags = sake_cpu::Flags::INITIAL;
        }
        cpu
    }

    /// 知らせの入口を通らずに開始関数から始まるスレッドが、まだ始めの状態のままか。
    ///
    /// # 契約
    /// - 後: 開始関数の始めで EAX も開始関数を指し、ESP がスタックの底のままなら真 @test(sake::guests suspend::the_default_host_matches_windows)
    fn fresh(&self) -> bool {
        self.cpu.eip == self.start && self.cpu.reg(sake_cpu::Reg::Eax) == self.start && at_first_frame(self.cpu.reg(sake_cpu::Reg::Esp))
    }

    /// 始めの状態のままのスレッドを、知らせの入口から始める (積まれた手続きを開始関数の前に呼ぶ所)。
    ///
    /// # 契約
    /// - 後: 始めの状態のままなら、知らせの入口から始まり、呼び終えて開始関数へ移る。他は変えない @test(sake::guests apcwait::the_default_host_matches_windows)
    pub(in crate::win) fn begin_at_gate(&mut self) {
        if self.fresh() {
            self.cpu.eip = Windows::attach_gate();
            self.attach = Some((self.start, TlsReason::ThreadAttach));
        }
    }
}
