//! x87 の命令の計算の実行: 参照実行器 (sake-cpu の `exec::step_inst`) で一つの命令を行う。メモリの相手は、他の作用が
//! 読んだ値を渡し、書く値を受け取る [`Bus`] ([`Operand`]、番地を見ない) で渡す。命令のバイト (FOP) はブロックのメモリから
//! 読む。

use sake_cpu::exec::{Bus, Exit, MemFault, step_inst};
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::x87::{StatusTo, X87};
use sake_cpu::inst::{Atomicity, Inst, Op, Trap};
use sake_cpu::{Cpu, Flags, Reg};

use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Unit, X87Step};

/// 読んだ値を渡し、書く値を受け取る、番地を見ないメモリ (命令のバイトは `code` から読む)。
struct Operand<'a, B> {
    /// 命令のバイトを読むメモリ。
    code: &'a mut B,
    /// 読む値 (下位から)。
    read: [u8; 12],
    /// 書いた値 (下位から)。
    written: [u8; 10],
    /// 書いたバイト数 (書かなければ 0)。
    len: usize,
}

impl<B: Bus> Bus for Operand<'_, B> {
    ///
    /// 篩型で絞らない: 番地と切れ端はどの値でも (読み書きは拒むだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, _addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        for (slot, byte) in out.iter_mut().zip(self.read.iter().chain(core::iter::repeat(&0))) {
            *slot = *byte;
        }
        Ok(())
    }

    ///
    /// 篩型で絞らない: 番地と切れ端はどの値でも (命令のバイト列を読むだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.code.fetch(addr, out)
    }

    ///
    /// 篩型で絞らない: 番地と切れ端はどの値でも (読み書きは拒むだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, _addr: u32, data: &[u8]) -> Result<(), MemFault> {
        for (slot, byte) in self.written.iter_mut().zip(data) {
            *slot = *byte;
        }
        self.len = data.len().min(self.written.len());
        Ok(())
    }
}

/// x87 の命令の計算の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Computed {
    /// 命令の後の x87 の状態。
    pub(super) fpu: Fpu,
    /// 作用の値 (FCOMI の形は EFLAGS の STATUS のビット、FNSTSW AX は状態語、レジスタへ書く MMX の命令はその値。他は 0)。
    pub(super) value: u32,
    /// 書く値 (下位から)。
    pub(super) written: [u8; 10],
    /// 書くバイト数 (書かなければ 0: 書かない命令と、隠していない例外を起こして書かなかった命令)。
    pub(super) len: usize,
}

/// 命令の前の状態 `cpu` (x87 は `fpu`、EFLAGS は `flags`) で、読んだ値 `src`・メモリの相手の実効アドレス `offset` から x87 の
/// 命令 `step` を行う。命令のバイトは `code` から読む。
///
/// # 契約
/// - 拒む: 待つ命令で隠していない例外が待っていれば、その例外の `Trap::FloatError` (#MF) を `Ok(Err(..))`。参照実行器が x87 の命令で起こさない止まり方 (メモリの失敗・境界・実行量・扱わない命令) か、解読できない命令の長さなら `Err(())` (内部の不変条件の違反)
/// - 後: 参照実行器が x87 の命令 `step.op` (メモリの相手は `src` の値) を行った後の x87 の状態、FCOMI の形なら後の EFLAGS の STATUS のビット・FNSTSW AX なら状態語、書いた値とバイト数 @test(x87_blocks_match_the_reference)
/// - 変える: なし
///
/// 篩型で絞らない: 状態の語と位置はどの値でも (参照の実行器が命令を実行するだけ)
#[flux_rs::spec(fn<B>(&mut B, X87Step, &Cpu, Fpu, u32, [u32; 3], u32) -> Result<Result<Computed, Trap>, ()>)]
pub(super) fn compute<B: Bus>(code: &mut B, step: X87Step, cpu: &Cpu, fpu: Fpu, flags: u32, src: [u32; 3], offset: u32) -> Result<Result<Computed, Trap>, ()> {
    let mut read = [0u8; 12];
    for (chunk, lane) in read.as_chunks_mut::<4>().0.iter_mut().zip(src) {
        *chunk = lane.to_le_bytes();
    }
    let mut bus = Operand { code, read, written: [0; 10], len: 0 };
    let mut cpu = Cpu { fpu, ..*cpu };
    cpu.eip = step.at;
    // TF は見ない (ブロックは TF = 0 のときだけ実行する)。
    cpu.flags = Flags::from_bits(flags & !Flags::TF);
        // 実効アドレスを平らな番地として持つ相手にする (参照実行器の FDP は実効アドレス。読み書きは番地を見ないメモリが受ける)。
    let op = match step.op {
        Unit::X87(op) => Op::X87(op.get().at_address(offset)),
        Unit::Mmx(op) => Op::Mmx(op.get().at_address(offset)),
    };
    let inst = Inst::new(step.len, op, Atomicity::Plain).ok_or(())?;
    match step_inst(&mut cpu, &mut bus, inst) {
        Ok(_) => {}
        Err(Exit::Trap(trap)) => return Ok(Err(trap)),
        // 小さなメモリは失敗せず、x87 の命令は境界・実行量・扱わない命令・セグメントの読み込みで止まらない。
        Err(Exit::Fault(_) | Exit::Budget | Exit::Gate(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_)) => return Err(()),
    }
    let value = match step.op {
        Unit::X87(op) if matches!(op.get(), X87::CompareFlags { .. }) => cpu.flags.bits() & Flags::STATUS,
        Unit::X87(op) if matches!(op.get(), X87::StoreStatus(StatusTo::Ax)) => cpu.reg(Reg::Eax) & 0xFFFF,
        Unit::X87(_) => 0,
        Unit::Mmx(op) => op.target().map(|target| cpu.reg(target.reg)).absent(Absent::Omitted, 0),
    };
    Ok(Ok(Computed { fpu: cpu.fpu, value, written: bus.written, len: bus.len }))
}
