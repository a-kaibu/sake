//! 32 ビットの関数の途中で x64 の手続きを呼び、戻ったら続ける所。
//!
//! 続き ([`crate::win::callback::Then`]) は 32 ビットの手続きと同じものを使う。手続きは、止まっている x64 のコードのスタックの下で動く。

use kome::ThreadId;
use sake_cpu::exec::MemFault;
use sake_x64::{Cpu, Reg};

use super::gate::{Level, copy_word, near};
use super::threads::TEB64_LAST_ERROR;
use crate::end::End;
use crate::guest::Va;
use crate::win::callback::Arg;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, GateTarget, TEB_LAST_ERROR, Windows, state};

/// レジスタで渡す引数の数。五つ目からはスタックに置く。
const IN_REGISTERS: usize = 4;

/// 手続きに入ったときのスタック: 戻り先、レジスタの引数の置き場 (32 バイト)、五つ目からの引数。戻り先を積む前の RSP は 16 の倍数。
///
/// # 契約
/// - 後: 入ったときの RSP と、そこから上へ書く語。RSP は 16 の倍数より 8 小さい @test(the_frame_is_aligned)
///
/// 篩型で絞らない: 番地はどの値でも (書けなければ書くときに断る)
fn entry_frame(rsp: u64, back: u64, args: &[u64]) -> (u64, Vec<u64>) {
    let mut words = vec![back];
    words.extend([0; IN_REGISTERS]);
    words.extend(args.iter().skip(IN_REGISTERS));
    let bytes = words.iter().skip(1).fold(0u64, |bytes, _| bytes.wrapping_add(8));
    ((rsp.wrapping_sub(bytes) & !15).wrapping_sub(8), words)
}

impl Windows {
    /// `target` が x64 の手続きか: x64 のプログラムの中で、32 ビットの DLL の中でも、32 ビットの関数の入口でもない番地。
    ///
    /// # 契約
    /// - 後: 32 ビットのプロセスなら偽 @test(sake::guests x64fls::the_default_host_matches_windows) @test(sake::guests fls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(in crate::win) fn wide_code(&self, target: u32) -> bool {
        if !self.is_wide() {
            return false;
        }
        match self.target_at(target) {
            Some(gate) => matches!(gate, GateTarget::Wide(_)),
            None => !self.core.modules.iter().any(|module| target.wrapping_sub(module.base) < module.size),
        }
    }

    /// 32 ビットの関数の中のスレッドを、x64 の手続き `target` の初めへ移す。スレッドは続けない。
    ///
    /// # 契約
    /// - 前: `target` は [`Windows::wide_code`] の番地 @caller
    /// - 拒む: スタックに置く中身のある引数 (形が幅で変わる) か、x64 の形のスレッドでなければ `End`。スタックへ書けなければ `Ok(Err(fault))` で、何も移さない
    /// - 後: 引数は RCX・RDX・R8・R9 とスタック、戻り先は手続きの戻り先の入口。最後のエラーは 32 ビットの側の値 @test(sake::guests x64fls::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(in crate::win) fn enter_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, target: u32, args: &[Arg]) -> Result<Result<(), MemFault>, End> {
        let process = self.core.process;
        let mut values = Vec::new();
        for arg in args {
            match arg {
                Arg::Value(value) => values.push(u64::from(*value)),
                Arg::Pointer(value) => values.push(*value),
                Arg::Frame(_) | Arg::Cleared { .. } => {}
                Arg::Block(_) | Arg::Linked { .. } => return Err(state("x64 の手続きへ渡す中身の形")),
            }
        }
        let back = self.gate_address(GateTarget::CallbackReturn).ok_or(state("手続きの戻り先の入口"))?;
        let narrow_teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let task = self.task_wide(thread)?;
        let (rip, rsp, teb) = (task.cpu.rip, task.cpu.reg(Reg::Rsp), task.teb);
        let (entry, words) = entry_frame(rsp, u64::from(back), &values);
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(fault) = abi::write_bytes(process, env, Va::new(near(rip, entry)?), &bytes).or_fault()? {
            return Ok(Err(fault));
        }
        copy_word(process, env, narrow_teb.wrapping_add(TEB_LAST_ERROR), teb.wrapping_add(TEB64_LAST_ERROR))?;
        let task = self.task_wide(thread)?;
        for (reg, value) in [Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9].into_iter().zip(values) {
            task.cpu.set_reg(reg, value);
        }
        task.cpu.set_reg(Reg::Rsp, entry);
        task.cpu.rip = u64::from(target);
        task.levels.push(Level::Called { rip, rsp });
        Ok(Ok(()))
    }

    /// x64 のコードが手続きの戻り先の入口に来た。呼んだ手続きの中なら、その外側の止まった所へ戻す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いか、最後のエラーを写せなければ `End`
    /// - 後: 呼んだ手続きの中でなければ偽で、何も変えない。中なら真で、RIP と RSP は呼ぶ前の値、32 ビットの側の EAX は RAX の下の 32 ビット、最後のエラーは手続きの残した値。他のレジスタと浮動小数点の設定は手続きの残したまま @test(sake::guests x64fls::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — 理由を覚える
    pub(super) fn left_callback(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu) -> Result<bool, End> {
        let task = self.task_wide(thread)?;
        let Some(Level::Called { rip, rsp }) = task.levels.last() else { return Ok(false) };
        let (rip, rsp, teb) = (*rip, *rsp, task.teb);
        task.levels.pop();
        task.cpu.rip = rip;
        task.cpu.set_reg(Reg::Rsp, rsp);
        let (result, _) = crate::win::calls::return_words_64(cpu.reg(Reg::Rax));
        let narrow = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        narrow.cpu.set_reg(sake_cpu::Reg::Eax, result);
        let narrow_teb = narrow.teb;
        copy_word(self.core.process, env, teb.wrapping_add(TEB64_LAST_ERROR), narrow_teb.wrapping_add(TEB_LAST_ERROR))?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::entry_frame;

    #[test]
    fn the_frame_is_aligned() {
        assert_eq!(entry_frame(0x1000, 7, &[1]), (0xFD8, vec![7, 0, 0, 0, 0]));
        assert_eq!(entry_frame(0xFF8, 7, &[1, 2, 3, 4, 5]), (0xFC8, vec![7, 0, 0, 0, 0, 5]));
    }
}
