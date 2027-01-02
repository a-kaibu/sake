//! 遠い分岐、呼び出し、復帰、IRET。記述子の表は OS が持つので実行器は命令を止め、実行の統括が表を渡して
//! [`Cpu::transfer_far`] で終える。読み書きと例外の順は Intel の CPU に合わせる。

use sake_cpu::Flags;
use sake_cpu::segment::{CodeReach, CodeSegment, DescriptorTable};
use sake_isa::{Addr64, Bus, MemFault};

use super::operand::widened;
use super::{Ctx, Done, Exit, Segment, Store, address_of, reach};
use crate::inst::{FarOp, MemRef, Trap};
use crate::state::{Cpu, Reg, Width, canonical};

/// 終えていない、コードセグメントをまたぐ命令。作れるのは参照実行器だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FarRequest {
    op: FarOp,
    /// 次の命令の番地。
    next: u64,
}

/// 遠く移れなかった理由。状態は命令の前のままである (呼び出しは、積んだ語をメモリに残す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarStop {
    /// CPU の例外 (正準でない番地や NT の #GP、スタックの #SS)。
    Trap(Trap),
    /// 表が許さないセレクタの #GP。値はセレクタで、誤りの符号は下の 2 ビットを落としたもの。
    Selector(u16),
    /// メモリアクセスが失敗した。
    Fault(MemFault<Addr64>),
    /// 32 ビットのコードへ移る命令。値はセレクタ。
    Compatibility(u16),
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// 遠く移る命令を、記述子の表を持つ実行の統括に渡して止まる。
    pub(super) const fn far(&self, op: FarOp) -> Result<Done, Exit> {
        Err(Exit::Far(FarRequest { op, next: self.next.rip }))
    }
}

/// 幅 `width` の値を読む。
fn load<B: Bus<Addr64>>(bus: &mut B, width: Width, addr: Addr64) -> Result<u64, FarStop> {
    widened(width, |out| bus.load(addr, out).map_err(FarStop::Fault))
}

/// 番地を確かめる関数の例外か、書き込みの失敗。他の理由では止まらない。
const fn stopped(exit: Exit) -> FarStop {
    match exit {
        Exit::Fault(fault) => FarStop::Fault(fault),
        Exit::Trap(trap) => FarStop::Trap(trap),
        Exit::Budget | Exit::Gate(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) | Exit::System(_) | Exit::Far(_) => FarStop::Trap(Trap::Protection),
    }
}

/// スタックの `at` の幅 `width` の語の番地。
fn slot(at: u64, width: Width) -> Result<Addr64, FarStop> {
    reach(at, width.bytes(), Segment::Stack).map_err(stopped)
}

/// `selector` の先が 64 ビットのコードであることを確かめる。
fn long<T: DescriptorTable + ?Sized>(table: &T, how: CodeReach, selector: u16) -> Result<(), FarStop> {
    match table.code(how, selector) {
        CodeSegment::Long => Ok(()),
        CodeSegment::Compatibility => Err(FarStop::Compatibility(selector)),
        CodeSegment::Refused => Err(FarStop::Selector(selector)),
    }
}

/// 正準な分岐先。
const fn landing(target: u64) -> Result<u64, FarStop> {
    if canonical(target) { Ok(target) } else { Err(FarStop::Trap(Trap::Protection)) }
}

/// 下の 16 ビット。
const fn word(value: u64) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

impl Cpu {
    /// 止まっていた遠く移る命令を、記述子の表 `table` を調べて終える。命令の後に起きるトラップがあれば返す。
    ///
    /// # Errors
    ///
    /// 移れない理由 ([`FarStop`])。
    ///
    /// # 契約
    /// - 前: `request` はこの状態の今の RIP で止まった命令 @caller
    /// - 拒む: 表が許さないセレクタ、正準でない番地、読み書きの失敗、NT の立った IRET、32 ビットのコードなら `FarStop`
    /// - 後: RIP と RSP (IRET はフラグも) を移った先のものにし、呼び出しは CS と次の RIP を積む。命令の前から TF が立っていれば一命令ごとのトラップ @test(sake-x64::far far_transfers_follow_the_descriptor_table)
    /// - 失敗: 変えうる bus — 呼び出しは、分岐先が正準でなくても積んだ語を残す
    pub fn transfer_far<B: Bus<Addr64>, T: DescriptorTable + ?Sized>(&mut self, bus: &mut B, table: &T, request: FarRequest) -> Result<Option<Trap>, FarStop> {
        let single_step = self.flags.any(Flags::TF);
        match request.op {
            FarOp::Jump { width, src } => {
                let (selector, target) = self.far_pointer(bus, width, src, request.next)?;
                long(table, CodeReach::Transfer, selector)?;
                self.rip = landing(target)?;
            }
            FarOp::Call { width, src } => {
                let (selector, target) = self.far_pointer(bus, width, src, request.next)?;
                long(table, CodeReach::Transfer, selector)?;
                let mut rsp = self.reg(Reg::Rsp);
                for value in [u64::from(self.selectors.get(sake_cpu::segmented::SegReg::Cs)), request.next] {
                    rsp = rsp.wrapping_sub(u64::from(width.bytes()));
                    Store::value(slot(rsp, width)?, width, value).write(bus).map_err(stopped)?;
                }
                self.rip = landing(target)?;
                self.set_reg(Reg::Rsp, rsp);
            }
            FarOp::Return { width, release } => {
                // CPU は CS を先に、下の 16 ビットだけ読む。
                let selector = self.popped_selector(bus, width, 1)?;
                let target = self.popped(bus, width, 0)?;
                long(table, CodeReach::Return, selector)?;
                self.rip = landing(target)?;
                let popped = u64::from(width.bytes()).wrapping_mul(2).wrapping_add(u64::from(release));
                self.set_reg(Reg::Rsp, self.reg(Reg::Rsp).wrapping_add(popped));
            }
            FarOp::InterruptReturn { width } => {
                if self.flags.any(Flags::NT) {
                    return Err(FarStop::Trap(Trap::Protection));
                }
                // CPU は RFLAGS、CS、RIP の順に読み、CS を調べてから SS、RSP の順に読む。
                let flags = self.popped(bus, width, 2)?;
                let selector = self.popped_selector(bus, width, 1)?;
                let target = self.popped(bus, width, 0)?;
                long(table, CodeReach::Return, selector)?;
                let data = self.popped_selector(bus, width, 4)?;
                let stack = self.popped(bus, width, 3)?;
                if !table.stack(data) {
                    return Err(FarStop::Selector(data));
                }
                self.rip = landing(target)?;
                let [low, high, third, fourth, ..] = flags.to_le_bytes();
                let value = u32::from_le_bytes([low, high, third, fourth]);
                let value = if width == Width::W16 { self.flags.word_popped(value) } else { value };
                self.flags = self.flags.popped(value);
                self.set_reg(Reg::Rsp, stack);
            }
        }
        Ok(single_step.then_some(Trap::SingleStep))
    }

    /// 遠いポインタのセレクタとオフセット。
    fn far_pointer<B: Bus<Addr64>>(&self, bus: &mut B, width: Width, src: MemRef, next: u64) -> Result<(u16, u64), FarStop> {
        let addr = address_of(self, next, src, width.bytes()).map_err(stopped)?;
        let offset = load(bus, width, addr)?;
        let after = MemRef { disp: src.disp.wrapping_add(u64::from(width.bytes())), ..src };
        let addr = address_of(self, next, after, Width::W16.bytes()).map_err(stopped)?;
        Ok((word(load(bus, Width::W16, addr)?), offset))
    }

    /// RSP から数えて `at` 番目の語。
    fn popped<B: Bus<Addr64>>(&self, bus: &mut B, width: Width, at: u8) -> Result<u64, FarStop> {
        load(bus, width, self.slot_at(width, at)?)
    }

    /// RSP から数えて `at` 番目の語のセレクタ。語の下の 16 ビットだけを読む。
    fn popped_selector<B: Bus<Addr64>>(&self, bus: &mut B, width: Width, at: u8) -> Result<u16, FarStop> {
        Ok(word(load(bus, Width::W16, slot(self.stack_word(width, at), Width::W16)?)?))
    }

    /// RSP から数えて `at` 番目の、幅 `width` の語の番地。
    fn slot_at(&self, width: Width, at: u8) -> Result<Addr64, FarStop> {
        slot(self.stack_word(width, at), width)
    }

    /// RSP から数えて `at` 番目の、幅 `width` の語の、確かめる前の番地。
    fn stack_word(&self, width: Width, at: u8) -> u64 {
        self.reg(Reg::Rsp).wrapping_add(u64::from(at).wrapping_mul(u64::from(width.bytes())))
    }
}

/// どのセレクタの先も移れない表。
struct NoEntries;

impl DescriptorTable for NoEntries {
    fn code(&self, _: CodeReach, _: u16) -> CodeSegment {
        CodeSegment::Refused
    }

    fn stack(&self, _: u16) -> bool {
        false
    }
}

impl Cpu {
    /// 記述子の表を持たない実行の統括が、`exit` で止まった遠い命令のうち表に依らず結果の決まるものを終える。表に依らず CPU が
    /// 拒むのは null のセレクタ (0 から 3) で、その #GP と、CPU の例外と、読み書きの失敗はその `Exit` にする。
    ///
    /// # 契約
    /// - 後: 表を引かないと決まらない遠い命令と、遠い命令でないものは `exit` のまま。状態は変えない
    ///   @test(sake-x64::far only_a_null_selector_is_decided_without_a_table)
    pub fn settle_untabled_far<B: Bus<Addr64>>(&mut self, bus: &mut B, exit: Exit) -> Exit {
        let Exit::Far(request) = exit else { return exit };
        match self.transfer_far(bus, &NoEntries, request) {
            Err(FarStop::Selector(selector)) if selector & !3 == 0 => Exit::Trap(Trap::Protection),
            Err(FarStop::Trap(trap)) => Exit::Trap(trap),
            Err(FarStop::Fault(fault)) => Exit::Fault(fault),
            Ok(_) | Err(FarStop::Selector(_) | FarStop::Compatibility(_)) => exit,
        }
    }
}
