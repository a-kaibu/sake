//! x86 の float の戻り値: 関数の終わりの `FLD m32` を、ゲストのスレッドの x87 の状態の上で行う。

use sake_cpu::exec::{Access, Bus, Cause, Exit, MemFault, step_inst};
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::x87::{Operand, Real, X87};
use sake_cpu::inst::{Atomicity, Inst, MemRef, Op, Trap};
use sake_cpu::{Cpu, Flags};

use super::{Env, Frame, Windows, state};
use crate::end::{Detail, End, Exception};
use kome::ThreadId;

/// 返す値だけがある 4 バイトのメモリ。
struct Word([u8; 4]);

impl Bus for Word {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        if addr != 0 || out.len() != self.0.len() {
            return Err(MemFault { addr, access: Access::Read, cause: Cause::NotPresent });
        }
        out.copy_from_slice(&self.0);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, _out: &mut [u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Execute, cause: Cause::NotPresent })
    }

    fn store(&mut self, addr: u32, _data: &[u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Write, cause: Cause::NotPresent })
    }
}

/// `FLD m32` (D9 /0、番地 32 ビットの 6 バイト)。
const LOAD: Inst = Inst { len: 6, op: Op::X87(X87::Load(Operand::Real(MemRef::absolute(0), Real::F32))), atomicity: Atomicity::Plain };

/// CPU の状態 `cpu` で `bits` の単精度の数を `FLD m32` で積んだ後の x87 の状態。
///
/// # 契約
/// - 拒む: 隠していない x87 の例外が待っているなどで命令が止まれば、その理由
/// - 後: 参照実行器の `FLD m32` と同じ状態 (値の変換と例外、C1、空きでない先への不定値) @test(a_float_is_returned_as_fld_does)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ビット列はどの値でも (単精度の全ての数)
#[flux_rs::spec(fn(Cpu, u32) -> Result<Fpu, Exit>)]
fn loaded(mut cpu: Cpu, bits: u32) -> Result<Fpu, Exit> {
    // 一命令ごとのトラップは、戻った後のゲストの命令に起きる。
    cpu.flags = cpu.flags.with(Flags::TF, 0);
    step_inst(&mut cpu, &mut Word(bits.to_le_bytes()), LOAD)?;
    Ok(cpu.fpu)
}

impl Windows {
    /// 単精度の戻り値を ST(0) に積み、スレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: `bits` を ST(0) に積み、EAX は変えずに、ESP と EIP を枠 `frame` にしてスレッドを実行待ちへ戻す。隠していない x87 の例外が待っていれば、積まずにその例外を上げる @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — レジスタを書いた後でスレッドを続けられずに止まる
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u32) -> Result<(), End>)]
    pub(super) fn resume_float(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, bits: u32) -> Result<(), End> {
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        match loaded(*cpu, bits) {
            Ok(fpu) => {
                cpu.fpu = fpu;
                let kept = cpu.reg(sake_cpu::Reg::Eax);
                self.resume(env, thread, frame, kept)
            }
            Err(Exit::Trap(Trap::FloatError(pending))) => {
                let eip = cpu.eip;
                self.raise(env, thread, Exception { code: crate::run::float_status(pending), eip, detail: Detail::Plain })
            }
            Err(Exit::Trap(_) | Exit::Budget | Exit::Gate(_) | Exit::Fault(_) | Exit::Unsupported(_) | Exit::TimeStamp) => Err(state("戻り値を積む命令")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Exit, Flags, Fpu, Trap, loaded};
    use proptest::prelude::*;
    use sake_cpu::Cpu;
    use sake_cpu::exec::step;
    use sake_harness::{CODE, DATA, Ram};

    /// 命令の領域に `FLD m32`、データの領域の頭に `bits` を置いて一命令を動かした x87 の状態。
    fn executed(mut cpu: Cpu, bits: u32) -> Result<Fpu, Exit> {
        let mut ram = Ram::new(true);
        let [a, b, c, d] = DATA.to_le_bytes();
        ram.code_mut()[..6].copy_from_slice(&[0xD9, 0x05, a, b, c, d]);
        ram.data_mut()[..4].copy_from_slice(&bits.to_le_bytes());
        step(&mut cpu, &mut ram).map(|_| cpu.fpu)
    }

    proptest! {
        /// 解読した命令の実行と同じ状態になる (全ての単精度のビット列・スタックの深さ・制御語)。
        #[test]
        fn a_float_is_returned_as_fld_does(bits: u32, depth in 0u32..=9, control in 0u16..0x1000, single: bool) {
            let mut cpu = Cpu::new(CODE);
            for value in 0..depth {
                if let Ok(fpu) = loaded(cpu, value.wrapping_mul(0x3F80_0001)) {
                    cpu.fpu = fpu;
                }
            }
            cpu.fpu.set_control(control);
            let expected = executed(cpu, bits);
            prop_assert_eq!(matches!(expected, Err(Exit::Trap(Trap::FloatError(_)))), cpu.fpu.pending());
            cpu.flags = cpu.flags.with(Flags::TF, if single { Flags::TF } else { 0 });
            prop_assert_eq!(loaded(cpu, bits), expected);
        }
    }
}
