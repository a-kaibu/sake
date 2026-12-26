//! 命令の作用を sake-cpu の参照実行器に行わせる窓口。x87 と MMX の命令は、32 ビットの CPU の写しの上でそのまま実行し、
//! 64 ビットのレジスタと番地との橋渡しだけをここで行う。

use sake_cpu::{Flags, Masked};
use sake_num::{Absent, OrAbsent as _};
use sake_cpu::alu::low32;
use sake_cpu::exec as narrow;
use sake_isa::{Access, Addr64, Bus, Cause, MemFault};

use crate::inst::{MemRef, Trap};
use crate::state::Cpu;

use super::{Ctx, Exit, Segment, Unsupported, fetch, linear, reach, segment_of, touch};

/// sake-cpu の実行器に見せるメモリ。番地 0 からがメモリのオペランドで、命令の列は RIP の下の 32 ビットの番地にある。
pub(super) struct Window<'a, B> {
    bus: &'a mut B,
    /// 正準かを確かめる前の、オペランドの番地と、その例外を決める範囲。
    operand: Option<(u64, Segment)>,
    /// 今の命令の番地。
    rip: u64,
    /// オペランドに触れられなかった理由 (64 ビットの番地で)。
    refused: Option<Exit>,
}

impl<'a, B: Bus<Addr64>> Window<'a, B> {
    /// 状態 `cpu` の今の命令 (次の命令の番地は `next`) の、メモリのオペランド `mem` を見せる窓口。
    #[flux_rs::spec(fn(&mut B, &Cpu, u64, Option<MemRef>) -> Window<B>)]
    pub(super) fn new(bus: &'a mut B, cpu: &Cpu, next: u64, mem: Option<MemRef>) -> Window<'a, B> {
        Window { bus, operand: mem.map(|mem| (linear(cpu, next, mem), segment_of(mem))), rip: cpu.rip, refused: None }
    }

    /// オペランドの `at` バイト目から `len` バイトの番地。
    fn reach(&self, at: u32, len: usize) -> Result<Addr64, Exit> {
        let (base, segment) = self.operand.absent(Absent::Omitted, (0, Segment::Data));
        // x87 と MMX のオペランドは 108 バイトまで。
        let Ok(len) = u8::try_from(len) else { return Err(Exit::Trap(Trap::Protection)) };
        reach(base.wrapping_add(u64::from(at)), len, segment)
    }

    /// 最初から `at` バイト目の `len` (8 まで) バイトを `access` できることを、中身を変えずに確かめる。
    ///
    /// # 契約
    /// - 拒む: 番地が正準でなければ `Trap(Protection)` か `Trap(Stack)`、触れられなければ `Fault`
    /// - 後: ゲストのメモリの中身は変わらない @test(random_instructions_match_the_cpu)
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u32, usize, Access) -> Result<(), Exit>)]
    pub(super) fn probe(&mut self, at: u32, len: usize, access: Access) -> Result<(), Exit> {
        let addr = self.reach(at, len)?;
        let mut bytes = [0; 8];
        let (bytes, _) = bytes.split_at_mut(len.min(8));
        touch(self.bus, addr, bytes, access)
    }

    /// オペランドの `at` バイト目から `len` バイトの番地。10 バイトのオペランドは下の 8 バイトと上の 2 バイトの順に触れるので、
    /// 上が正準の番地に無くても、下に触れられない例外が先になる。
    ///
    /// # 契約
    /// - 拒む: 10 バイトの下の 8 バイトに触れられなければ `Fault`、正準でなければ `Trap(Protection)` か `Trap(Stack)`
    /// - 後: 64 ビットの番地 @test(random_instructions_match_the_cpu)
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u32, usize, Access) -> Result<Addr64, Exit>)]
    fn halves(&mut self, at: u32, len: usize, access: Access) -> Result<Addr64, Exit> {
        if len == 10 {
            self.probe(at, 8, access)?;
        }
        self.reach(at, len)
    }

    /// 触れられなかった理由を控える。
    #[flux_rs::spec(fn(&mut Self, u32, Access, Exit) -> MemFault)]
    const fn refuse(&mut self, addr: u32, access: Access, refused: Exit) -> MemFault {
        self.refused = Some(refused);
        MemFault { addr, access, cause: Cause::NotPresent }
    }
}

impl<B: Bus<Addr64>> Bus for Window<'_, B> {
    /// `out` の長さだけ読んだ。
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let loaded = self.halves(addr, out.len(), Access::Read).and_then(|at| self.bus.load(at, out).map_err(Exit::Fault));
        loaded.map_err(|exit| self.refuse(addr, Access::Read, exit))
    }

    /// 命令は解読できているので、その長さまでは必ず読める。先の、読めないバイトは 0 にする。
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let (bytes, _, _) = fetch(self.bus, self.rip.wrapping_add(u64::from(addr.wrapping_sub(low32(self.rip)))));
        for (byte, from) in out.iter_mut().zip(bytes) {
            *byte = from;
        }
        Ok(())
    }

    /// `data` を書いた。
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let stored = self.halves(addr, data.len(), Access::Write).and_then(|at| self.bus.store(at, data).map_err(Exit::Fault));
        stored.map_err(|exit| self.refuse(addr, Access::Write, exit))
    }
}

/// x87 と MMX の命令を行わせる、32 ビットの CPU の写し。
///
/// # 契約
/// - 後: EIP が RIP の下の 32 ビット、x87 の状態と、TF を落としたフラグが `old` のもの、他は始めの状態 @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 状態はどの値でも写す
pub(super) const fn narrow_cpu(old: &Cpu) -> sake_cpu::Cpu {
    let mut cpu = sake_cpu::Cpu::new(low32(old.rip));
    cpu.fpu = old.fpu;
    cpu.regs.flags = old.flags.with(Masked { mask: Flags::TF, value: 0 });
    cpu
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// 命令 `op` を、32 ビットの CPU の写し `cpu` の上で sake-cpu の実行器に行わせる。
    ///
    /// # 契約
    /// - 前: `op` は x87 か MMX の命令で、メモリの相手は番地 0。`cpu` の EIP は RIP の下の 32 ビットで、TF は立っていない @caller
    /// - 拒む: 待っている隠していない例外は `Trap(FloatError)`、SSE の例外は `Trap(SimdError)`、番地が正準でなければ `Trap(Protection)` か `Trap(Stack)`、メモリに触れられなければ `Fault`
    /// - 後: `op` の作用を `cpu` とメモリに行った @test(random_instructions_match_the_cpu)
    /// - 変える: cpu, self.bus
    /// - 失敗: 変えうる cpu, self.bus — `cpu` には、命令が止まっても残る変化 (MXCSR のフラグ・MMX の状態への移り) だけがある。Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    pub(super) fn narrowed(&mut self, cpu: &mut sake_cpu::Cpu, op: sake_cpu::inst::Op, mem: Option<MemRef>) -> Result<(), Exit> {
        let inst = sake_cpu::inst::Inst { len: 1, op, atomicity: sake_cpu::inst::Atomicity::Plain, seg: sake_cpu::inst::Seg::Flat };
        let rip = self.old.rip;
        let mut window = Window::new(self.bus, self.old, self.next.rip, mem);
        let stopped = narrow::step_inst(cpu, &mut window, inst);
        match (stopped, window.refused) {
            (Ok(_), _) => Ok(()),
            (Err(_), Some(exit)) => Err(exit),
            (Err(narrow::Exit::Trap(sake_cpu::inst::Trap::FloatError(pending))), None) => Err(Exit::Trap(Trap::FloatError(pending))),
            (Err(narrow::Exit::Trap(sake_cpu::inst::Trap::SimdError(unmasked))), None) => Err(Exit::Trap(Trap::SimdError(unmasked))),
            // x87 と MMX の命令が止まる理由は上の四つだけ。ここへ来たなら、この実行器が扱えなかった。
            (Err(_), None) => Err(Exit::Unsupported(Unsupported { rip, bytes: [0; 15], len: 0 })),
        }
    }
}
