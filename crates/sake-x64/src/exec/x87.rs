//! x87 の命令の作用。命令そのものは sake-cpu の参照実行器が行い、ここでは 64 ビットの番地と FIP・FDP の上の半分だけを受け持つ。

use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_cpu::exec as narrow;
use sake_cpu::inst::x87::{Layout, X87};
use sake_isa::{Access, Addr64, Bus, Cause, MemFault};

use crate::inst::{MemRef, Trap};
use crate::state::{High, Reg, RegRef, Width};

use super::{Ctx, Done, Exit, Unsupported, fetch, linear, offset_of, reach, segment_of, touch};

/// sake-cpu の実行器に見せるメモリ。番地 0 からがメモリのオペランドで、命令の列は RIP の下の 32 ビットの番地にある。
struct Window<'a, B> {
    bus: &'a mut B,
    /// 正準かを確かめる前の、オペランドの番地と、その例外を決める範囲。
    operand: Option<(u64, super::Segment)>,
    /// 今の命令の番地。
    rip: u64,
    /// オペランドに触れられなかった理由 (64 ビットの番地で)。
    refused: Option<Exit>,
}

impl<B: Bus<Addr64>> Window<'_, B> {
    /// オペランドの `at` バイト目から `len` バイトの番地。
    ///
    /// # 契約
    /// - 拒む: 正準でなければ `Trap(Protection)` か `Trap(Stack)`
    /// - 後: 64 ビットの番地
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&Self, u32, usize) -> Result<Addr64, Exit>)]
    fn reach(&self, at: u32, len: usize) -> Result<Addr64, Exit> {
        let (base, segment) = self.operand.unwrap_or((0, super::Segment::Data));
        // x87 のオペランドは 108 バイトまで。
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
    fn probe(&mut self, at: u32, len: usize, access: Access) -> Result<(), Exit> {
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
    ///
    /// # 契約
    /// - 後: `refused` を控え、sake-cpu の実行器を止める 32 ビットの番地の失敗を返す
    /// - 変える: self.refused
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u32, Access, Exit) -> MemFault)]
    const fn refuse(&mut self, addr: u32, access: Access, refused: Exit) -> MemFault {
        self.refused = Some(refused);
        MemFault { addr, access, cause: Cause::NotPresent }
    }
}

impl<B: Bus<Addr64>> Bus for Window<'_, B> {
    /// # 契約
    /// - 拒む: オペランドの `addr` バイト目からが正準でないか読めなければ fault (64 ビットの理由は `refused`)
    /// - 後: `out` の長さだけ読んだ
    /// - 変える: out, self.bus, self.refused
    /// - 失敗: 変えうる out, self.bus, self.refused — 理由を控える。`out` の中身は Bus の実装による
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let loaded = self.halves(addr, out.len(), Access::Read).and_then(|at| self.bus.load(at, out).map_err(Exit::Fault));
        loaded.map_err(|exit| self.refuse(addr, Access::Read, exit))
    }

    /// 命令は解読できているので、その長さまでは必ず読める。先の、読めないバイトは 0 にする。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 今の命令からの命令のバイトを読んだ
    /// - 変える: out, self.bus
    /// - 失敗: 変えうる self.bus — 起きない (常に Ok)
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let (bytes, _, _) = fetch(self.bus, self.rip.wrapping_add(u64::from(addr.wrapping_sub(low32(self.rip)))));
        for (byte, from) in out.iter_mut().zip(bytes) {
            *byte = from;
        }
        Ok(())
    }

    /// # 契約
    /// - 拒む: オペランドの `addr` バイト目からが正準でないか書けなければ fault (64 ビットの理由は `refused`)
    /// - 後: `data` を書いた
    /// - 変える: self.bus, self.refused
    /// - 失敗: 変えうる self.bus, self.refused — 理由を控える。ゲストのメモリの中身は変えない
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let stored = self.halves(addr, data.len(), Access::Write).and_then(|at| self.bus.store(at, data).map_err(Exit::Fault));
        stored.map_err(|exit| self.refuse(addr, Access::Write, exit))
    }
}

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
        (Layout::Bits32, true) => (access, 4, 27),
        (Layout::Bits16, true) => (access, 2, 13),
        (Layout::Bits32, false) => (access, 4, 107),
        (Layout::Bits16, false) => (access, 2, 93),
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
        let operand = mem.map(|mem| (linear(old, after, mem), segment_of(mem)));
        let mut cpu = sake_cpu::Cpu::new(low32(old.rip));
        cpu.fpu = old.fpu;
        cpu.regs.flags = old.flags.with(Flags::TF, 0);
        cpu.regs.set_reg(sake_cpu::Reg::Eax, low32(old.reg(Reg::Rax)));
        let inst = sake_cpu::inst::Inst { len: 1, op: sake_cpu::inst::Op::X87(op), atomicity: sake_cpu::inst::Atomicity::Plain };
        let mut window = Window { bus: self.bus, operand, rip: old.rip, refused: None };
        if let Some((access, field, last)) = image(op)
            && !(op.waits() && old.fpu.pending())
        {
            // 環境と像の命令は、最初の欄と最後のバイトに触れられるかを先に調べる (Intel の CPU で確かめた)。
            window.probe(0, field, access)?;
            window.probe(last, 1, access)?;
        }
        let stopped = narrow::step_inst(&mut cpu, &mut window, inst);
        let refused = window.refused;
        match (stopped, refused) {
            (Ok(_), _) => {}
            (Err(_), Some(exit)) => return Err(exit),
            (Err(narrow::Exit::Trap(sake_cpu::inst::Trap::FloatError(pending))), None) => return Err(Exit::Trap(Trap::FloatError(pending))),
            // x87 の命令が止まる理由は上の三つだけ。ここへ来たなら、この実行器が扱えなかった。
            (Err(_), None) => return Err(Exit::Unsupported(Unsupported { rip: old.rip, bytes: [0; 15], len: 0 })),
        }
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

/// # 契約
/// - 後: `value` の上の 32 ビット
///
/// 篩型で絞らない: 番地は全てのビットの並び
#[flux_rs::spec(fn(u64) -> u32)]
const fn high32(value: u64) -> u32 {
    low32(value >> 32)
}
