//! 命令の作用を sake-cpu の参照実行器に行わせる窓口。x87 と MMX の命令は、32 ビットの CPU の写しの上でそのまま実行し、
//! 64 ビットのレジスタと番地との橋渡しだけをここで行う。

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
    ///
    /// # 契約
    /// - 後: `mem` が番地 0 から見える窓口
    /// - 変える: bus
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&mut B, &Cpu, u64, Option<MemRef>) -> Window<B>)]
    pub(super) fn new(bus: &'a mut B, cpu: &Cpu, next: u64, mem: Option<MemRef>) -> Window<'a, B> {
        Window { bus, operand: mem.map(|mem| (linear(cpu, next, mem), segment_of(mem))), rip: cpu.rip, refused: None }
    }

    /// オペランドの `at` バイト目から `len` バイトの番地。
    ///
    /// # 契約
    /// - 拒む: 正準でなければ `Trap(Protection)` か `Trap(Stack)`
    /// - 後: 64 ビットの番地
    ///
    /// 篩型で絞らない: 番地は全てのビットの並び
    #[flux_rs::spec(fn(&Self, u32, usize) -> Result<Addr64, Exit>)]
    fn reach(&self, at: u32, len: usize) -> Result<Addr64, Exit> {
        let (base, segment) = self.operand.unwrap_or((0, Segment::Data));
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
