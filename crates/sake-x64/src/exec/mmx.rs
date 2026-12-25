//! MMX の命令の作用。命令そのものは sake-cpu の参照実行器が行い、ここでは 64 ビットの番地と、REX で広がるレジスタだけを受け持つ。

use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_cpu::ieee::Size;
use sake_cpu::inst::Place;
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::sse::{Lane, Xmm};
use sake_cpu::sse::Mxcsr;
use sake_cpu::sse::lanes::lane;
use sake_isa::{Access, Addr64, Bus};

use crate::inst::{MemRef, Other};
use crate::state::{RegRef, Width};

use super::narrow::Window;
use super::{Ctx, Done, Exit};

/// 汎用レジスタへ書く命令の、書く幅。
///
/// # 契約
/// - 拒む: 汎用レジスタへ書かない命令なら `None`
/// - 後: XMM の下の 64 ビットの代わりに書く MOVQ なら 64 ビット、他は 32 ビット (上の 32 ビットは 0 になる) @test(random_instructions_match_the_cpu)
const fn written(op: Mmx) -> Option<Width> {
    match op {
        Mmx::ToXmm { .. } => Some(Width::W64),
        Mmx::MoveFromMm { dst: Place::Reg(_), .. } | Mmx::MoveMask { .. } | Mmx::ExtractWord { .. } => Some(Width::W32),
        Mmx::MoveFromMm { dst: Place::Mem(_), .. }
        | Mmx::MoveToMm { .. }
        | Mmx::Move { .. }
        | Mmx::Int { .. }
        | Mmx::Bits { .. }
        | Mmx::Mix { .. }
        | Mmx::Shift { .. }
        | Mmx::Shuffle { .. }
        | Mmx::InsertWord { .. }
        | Mmx::MaskedStore { .. }
        | Mmx::FromXmm { .. }
        | Mmx::FromInts { .. }
        | Mmx::ToInts { .. }
        | Mmx::Empty => None,
    }
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// # 契約
    /// - 前: `op` のメモリの相手は番地 0 (`Mmx::at_address`) で、本当の相手は `mem`。レジスタの相手の番号は `other` の番号の下の 3 ビット @caller
    /// - 拒む: 隠していない x87 の例外が待っていれば `Trap(FloatError)`、SSE の例外は `Trap(SimdError)`、番地が正準でないか 16 の倍数を求める命令でそうでなければ `Trap(Protection)` か `Trap(Stack)`、メモリに触れられなければ `Fault`
    /// - 後: MMX の命令 `op` の作用を写しとメモリに書いた @test(random_instructions_match_the_cpu)
    /// - 変える: self
    /// - 失敗: 変えうる self.next, self.bus — 命令が止まっても残る x87 の状態と MXCSR。Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    pub(super) fn mmx(&mut self, op: Mmx, mem: Option<MemRef>, other: Option<Other>) -> Result<Done, Exit> {
        let old = self.old;
        if let Some(mem) = mem
            && !(op.waits() && old.fpu.pending())
        {
            if let Mmx::ToInts { size: Size::Double, src: Xmm::Mem(_), .. } = op {
                self.simd_address(mem, 16, true)?;
            }
            // MASKMOVQ は、印によらず 8 バイト全てに書けることを調べる。
            if let Mmx::MaskedStore { .. } = op
                && let Err(exit) = Window::new(self.bus, self.old, self.next.rip, Some(mem)).probe(0, 8, Access::Write)
            {
                let _ = self.next.fpu.enter_mmx();
                return Err(exit);
            }
        }
        let mut cpu = sake_cpu::Cpu::new(low32(old.rip));
        cpu.fpu = old.fpu;
        cpu.regs.flags = old.flags.with(Flags::TF, 0);
        cpu.sse.set_mxcsr_bits(old.mxcsr.bits());
        let number = match other {
            Some(Other::Gpr(reg)) => {
                let number = reg.low();
                cpu.regs.set_reg(sake_cpu::Reg::from_bits(number), low32(old.reg(reg)));
                cpu.sse.set_xmm(number, u128::from(old.reg(reg)));
                number
            }
            Some(Other::Xmm(reg)) => {
                let number = reg.low();
                cpu.sse.set_xmm(number, old.xmm(reg));
                number
            }
            None => 0,
        };
        let done = self.narrowed(&mut cpu, sake_cpu::inst::Op::Mmx(op), mem);
        self.next.fpu = cpu.fpu;
        self.next.mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
        done?;
        match (other, written(op)) {
            (Some(Other::Gpr(reg)), Some(Width::W64)) => self.next.set_reg(reg, lane(cpu.sse.reg(number), Lane::Q, 0)),
            (Some(Other::Gpr(reg)), Some(width)) => self.next.set_part(width, RegRef::Low(reg), u64::from(cpu.regs.reg(sake_cpu::Reg::from_bits(number)))),
            (Some(Other::Xmm(reg)), _) => self.next.set_xmm(reg, cpu.sse.reg(number)),
            (Some(Other::Gpr(_)), None) | (None, _) => {}
        }
        Ok(Done::NOTHING)
    }
}
