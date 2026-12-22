//! x87 の命令の作用。命令そのものは sake-cpu の参照実行器が行い、ここでは 64 ビットの番地と FIP・FDP の上の半分だけを受け持つ。

use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_cpu::inst::x87::{Layout, X87};
use sake_isa::{Access, Addr64, Bus};

use crate::inst::MemRef;
use crate::state::{High, Reg, RegRef, Width, high32};

use super::narrow::Window;
use super::{Ctx, Done, Exit, offset_of};

/// FIP・FDP をまとめて読むか、0 にする命令か (環境の 32 ビットの形は下の半分だけを持つ)。
///
/// # 契約
/// - 後: FLDENV・FRSTOR・FNSAVE・FNINIT なら `true` @test(random_instructions_match_the_cpu)
const fn replaces_pointers(op: X87) -> bool {
    matches!(op, X87::LoadEnv(..) | X87::Restore(..) | X87::Save(..) | X87::Init)
}

/// 環境と像の命令の、触れ方・欄のバイト数・最後のバイトの場所。
///
/// # 契約
/// - 拒む: 環境か像を読み書きする命令でなければ `None`
/// - 後: 触れ方と、最初の欄のバイト数と、最後のバイトの場所
#[flux_rs::spec(fn(X87) -> Option<(Access, usize{v: v <= 4}, u32{v: v < 108})>)]
const fn image(op: X87) -> Option<(Access, usize, u32)> {
    let (access, layout, env) = if let X87::StoreEnv(_, layout) = op {
        (Access::Write, layout, true)
    } else if let X87::LoadEnv(_, layout) = op {
        (Access::Read, layout, true)
    } else if let X87::Save(_, layout) = op {
        (Access::Write, layout, false)
    } else if let X87::Restore(_, layout) = op {
        (Access::Read, layout, false)
    } else {
        return None;
    };
    Some(match (layout, env) {
        (Layout::Bits32 | Layout::Real32, true) => (access, 4, 27),
        (Layout::Bits16 | Layout::Real16, true) => (access, 2, 13),
        (Layout::Bits32 | Layout::Real32, false) => (access, 4, 107),
        (Layout::Bits16 | Layout::Real16, false) => (access, 2, 93),
    })
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// メモリへの書き込みは、sake-cpu の実行器が他の全ての読み出しと計算の後に一度だけ行う (この命令の最後の、失敗しうる作用)。
    ///
    /// # 契約
    /// - 前: `op` のメモリの相手は番地 0 (`X87::at_address`)、本当の相手は `mem` @caller
    /// - 拒む: 待つ命令で隠していない例外が待っていれば `Trap(FloatError)`、番地が正準でなければ `Trap(Protection)` か `Trap(Stack)`、メモリに触れられなければ `Fault`
    /// - 後: x87 の命令 `op` の作用を写しとメモリに書いた @test(random_instructions_match_the_cpu)
    /// - 変える: self
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    pub(super) fn x87(&mut self, op: X87, mem: Option<MemRef>) -> Result<Done, Exit> {
        let (old, after) = (self.old, self.next.rip);
        let mut cpu = sake_cpu::Cpu::new(low32(old.rip));
        cpu.fpu = old.fpu;
        cpu.regs.flags = old.flags.with(Flags::TF, 0);
        cpu.regs.set_reg(sake_cpu::Reg::Eax, low32(old.reg(Reg::Rax)));
        if let Some((access, field, last)) = image(op)
            && !(op.waits() && old.fpu.pending())
        {
            // 環境と像の命令は、最初の欄と最後のバイトに触れられるかを先に調べる (Intel の CPU で確かめた)。
            let mut window = Window::new(self.bus, self.old, self.next.rip, mem);
            window.probe(0, field, access)?;
            window.probe(last, 1, access)?;
        }
        self.narrowed(&mut cpu, sake_cpu::inst::Op::X87(op), mem)?;
        self.next.flags = cpu.regs.flags.with(Flags::TF, old.flags.bits());
        self.next.set_part(Width::W16, RegRef::Low(Reg::Rax), u64::from(cpu.regs.reg(sake_cpu::Reg::Eax)));
        self.next.fpu = cpu.fpu;
        if replaces_pointers(op) {
            self.next.fpu_high = High::ZERO;
        } else if !op.control() {
            self.next.fpu_high.ip = high32(old.rip);
            // FDP は、隠していない例外を起こした命令だけが書く。待たずに始まった命令の後で待っていれば、この命令が起こした。
            if let Some(mem) = mem
                && cpu.fpu.pending()
            {
                let data = offset_of(old, after, mem);
                self.next.fpu.last_data = low32(data);
                self.next.fpu_high.data = high32(data);
            }
        }
        Ok(Done::NOTHING)
    }
}
