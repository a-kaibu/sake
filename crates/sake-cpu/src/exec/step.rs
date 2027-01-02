//! 命令の取り出しと解読、一つずつの実行。

use sake_num::{Absent, OrAbsent as _};
use crate::decode::{DecodeError, MAX_LEN, decode};
use crate::inst::{Seg, Trap};
use crate::segment::Selectors;
use crate::state::{Cpu, Flags};
use sake_isa::{Bus, MemFault};
use crate::exec::x87;
use super::{Ctx, Exit, Gate, Ran, Saved, Stepped, StoreFault, Unsupported, completed};

/// EIP の命令を、読める範囲で読む。読めた数と、途中で失敗したならその失敗を返す。
#[flux_rs::spec(fn(&mut B, u32) -> ([u8; 15], u8, Option<MemFault>))]
pub(crate) fn fetch<B: Bus>(bus: &mut B, eip: u32) -> ([u8; 15], u8, Option<MemFault>) {
    let mut bytes = [0; 15];
    if bus.fetch(eip, &mut bytes).is_ok() {
        return (bytes, MAX_LEN, None);
    }
    // 命令が読める範囲の終わり近くにある。一バイトずつ、読めるところまで読む。
    let mut len = 0;
    let mut addr = eip;
    for byte in &mut bytes {
        if let Err(fault) = bus.fetch(addr, core::slice::from_mut(byte)) {
            return (bytes, len, Some(fault));
        }
        len = len.wrapping_add(1);
        addr = addr.wrapping_add(1);
    }
    (bytes, len, None)
}

/// `eip` の命令を読んで解読する。読めない・解読できないなら、その命令を実行したときの止まる
/// 理由 (状態は変えない) を返す。コンパイラも、翻訳する命令をここで読む。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`、15 バイトを超えれば `Trap(TooLong)`、扱わない命令は `Unsupported`、定義されていない命令は `Trap(InvalidOpcode)`
/// - 後: `eip` の命令の解読 @test(sake-cpu::exec contract::unsupported_and_undefined_instructions_are_different) @test(sake-cpu::exec contract::an_instruction_longer_than_fifteen_bytes_is_refused) @test(sake-cpu::exec contract::fetching_past_the_end_of_memory_faults_as_execute)
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない) @test(sake-cpu::exec contract::fetching_past_the_end_of_memory_faults_as_execute)
#[flux_rs::spec(fn(&mut B, u32) -> Result<crate::inst::Inst, Exit>)]
pub fn fetch_decode<B: Bus>(bus: &mut B, eip: u32) -> Result<crate::inst::Inst, Exit> {
    let (bytes, len, fault) = fetch(bus, eip);
    decoded(&bytes, (len, fault), eip).inst
}

/// `eip` から読めた `len` バイトの `bytes` の解読。`fault` は続きを読めなかった理由。
pub(super) fn decoded(bytes: &[u8; 15], (len, fault): (u8, Option<MemFault>), eip: u32) -> Decoded {
    let inst = match decode(bytes.get(..usize::from(len)).absent(Absent::PastEnd, bytes), eip) {
        Ok(inst) => Ok(inst),
        // 15 バイト読めていれば `Short` にはならない。読めなかった理由が必ずある。
        Err(DecodeError::Short) => Err(fault.map(Exit::Fault).absent(Absent::Omitted, Exit::Trap(Trap::TooLong))),
        Err(DecodeError::Unsupported) => Err(Exit::Unsupported(Unsupported { eip, bytes: *bytes, len })),
        Err(DecodeError::Invalid) => Err(Exit::Trap(Trap::InvalidOpcode)),
        Err(DecodeError::TooLong) => Err(Exit::Trap(Trap::TooLong)),
    };
    Decoded { eip, inst }
}

/// `eip` の命令の実行で起きたメモリアクセスの失敗 `fault` を報せる形 (翻訳した実行が、参照実行器と同じ失敗を報せるために使う)。
/// 命令がもう読めないとき (実行の後でページが変わった) は、起きたままの失敗。
///
/// # 契約
/// - 後: 読んで書き戻す命令で読み出しの失敗なら書き込みの失敗、他はそのまま @test(sake::guests addr16::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut B, u32, MemFault) -> MemFault)]
pub fn reported<B: Bus>(bus: &mut B, eip: u32, fault: MemFault) -> MemFault {
    match fetch_decode(bus, eip) {
        Ok(inst) => inst.op.reported(fault),
        Err(_unreadable) => fault,
    }
}

/// 命令を一つ実行する。
///
/// 失敗のうち [`Exit::Fault`]・[`Exit::Unsupported`] と、命令の先頭を指す例外
/// (`DivideError`・`InvalidOpcode`・`Privileged`・`TooLong`・`FloatError`) では、状態は変わらない。
/// それ以外のトラップでは、命令は完了している。
///
/// # 契約
/// - 拒む: 止まる理由 (fault、扱わない命令、CPU の例外、ソフトウェア割り込み、一命令ごとのトラップ)
/// - 後: 命令を一つ (文字列命令では一回の繰り返し) 実行し、書き込みは他の全ての読み出しの後に一度だけ行い、未定義にしたフラグのビットを返す @test(the_reference_interpreter_matches_the_real_cpu) @test(a_faulting_store_changes_nothing) @test(push_and_pop_move_the_stack_by_four)
/// - 失敗: 変えうる cpu.regs, cpu.fpu, cpu.sse, bus — 命令の後のトラップ (INT3・INTO・INT n・一命令ごとのトラップ) では命令は完了して状態とメモリを書く。#XM では MXCSR の例外のフラグ (MMX の変換では x87 から MMX の状態への移りも) だけを書く。fault・扱わない命令・命令の先頭を指す例外では状態もメモリも変えない (MMX の命令の書き込みの fault では、実機と同じく x87 の TOP を 0 にし、MASKMOVQ は全てのレジスタを空きでなくもする。Bus の実装は失敗の理由を控えてよい) @test(a_faulting_store_changes_nothing) @test(a_faulting_call_does_not_push_the_return_address) @test(division_errors_say_why_and_leave_the_state)
pub fn step<B: Bus>(cpu: &mut Cpu, bus: &mut B) -> Result<Stepped, Exit> {
    let decoded = decode_at(bus, cpu.eip);
    step_decoded(cpu, bus, decoded)
}

/// 番地 `eip` で読んで解読した命令 (読めない・解読できないなら、その命令を実行したときの止まる理由)。
/// 作れるのは [`decode_at`] だけで、[`step_decoded`] は解読し直さずに実行する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub(super) eip: u32,
    pub(super) inst: Result<crate::inst::Inst, Exit>,
}

impl Decoded {
    /// 解読した命令 (読めない・解読できないなら止まる理由)。
    ///
    /// # 契約
    /// - 拒む: [`fetch_decode`] が拒む理由
    /// - 後: 解読した命令 @test(a_decoded_step_matches_the_plain_step)
    pub const fn inst(&self) -> Result<crate::inst::Inst, Exit> {
        self.inst
    }
}

/// `eip` の命令を読んで解読し、[`step_decoded`] へ渡せる形にする (区切りを調べてから同じ命令を実行する
/// 参照実行器が、命令を二度読んで解読しないため)。
///
/// # 契約
/// - 後: `eip` と [`fetch_decode`] の結果 @test(a_decoded_step_matches_the_plain_step)
#[flux_rs::sig(fn(&mut B, eip: u32) -> Decoded)]
pub fn decode_at<B: Bus>(bus: &mut B, eip: u32) -> Decoded {
    Decoded { eip, inst: fetch_decode(bus, eip) }
}

/// [`decode_at`] で解読した命令を一つ実行する ([`step`] と同じ意味)。`decoded` が今の EIP で解読したもので
/// なければ、今の EIP で読み直す。
///
/// # 契約
/// - 拒む: [`step`] と同じ
/// - 後: [`step`] と同じ。命令は今の EIP で解読したもの (`decoded` がそうなら読み直さない) @test(a_decoded_step_matches_the_plain_step)
/// - 失敗: 変えうる cpu.regs, cpu.fpu, cpu.sse, bus — [`step`] と同じ @test(a_decoded_step_matches_the_plain_step) @test(a_faulting_store_changes_nothing)
pub fn step_decoded<B: Bus>(cpu: &mut Cpu, bus: &mut B, decoded: Decoded) -> Result<Stepped, Exit> {
    let eip = cpu.eip;
    let inst = if decoded.eip == eip { decoded.inst? } else { fetch_decode(bus, eip)? };
    step_inst(cpu, bus, inst)
}

/// 触れた番地の最上位のビットだけを、触れた順に覚える空のメモリ (読むと 0)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Probe {
    pub(super) halves: u64,
}

impl Probe {
    /// これまでの番地の列の後に `addr` を足した。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn touch(&mut self, addr: u32) {
        self.halves = self.halves.rotate_left(1) ^ u64::from(addr >> 31);
    }
}

impl Bus for Probe {
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.touch(addr);
        out.fill(0);
        Ok(())
    }

    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.load(addr, out)
    }

    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, _data: &[u8]) -> Result<(), MemFault> {
        self.touch(addr);
        Ok(())
    }
}

/// 状態 `cpu` での命令 `inst` が、接頭辞の選ぶセグメントを通してメモリに触れるか。基底を 0 と 2^31 にした二つの写しで
/// 実行し、触れる番地が変わるかを見る。空のセグメントを選んだ命令だけがここへ来るので、他の命令は番地を求める度に
/// 空かどうかを調べない。
///
/// # 契約
/// - 後: 命令がそのセグメントの番地に触れる (触れる前に止まるなら `false`) @test(an_access_through_an_empty_segment_is_a_protection_fault)
#[cold]
pub(super) fn touches_segment(cpu: &Cpu, inst: crate::inst::Inst) -> bool {
    let halves = |base| {
        let mut copy = *cpu;
        copy.selectors = Selectors::WINDOWS;
        copy.regs.fs_base = base;
        copy.regs.gs_base = base;
        let mut probe = Probe::default();
        // 止まり方は基底に依らない (空のメモリは失敗しない)。
        let stopped = step_inst(&mut copy, &mut probe, inst).err();
        (probe, stopped)
    };
    halves(0) != halves(1 << 31)
}

/// 解読した命令 `inst` を今の EIP の命令として一つ実行する ([`step`] と同じ意味。命令のバイトは読まない)。Guest SSA の
/// ブロックの実行 (sake-ssa の eval) が、x87 の命令を参照実行器そのもので行うのに使う。
///
/// # 契約
/// - 拒む: [`step`] と同じ (読めない・解読できない命令を除く)
/// - 後: [`step`] と同じ。命令は `inst` (次の EIP は今の EIP に `inst.len` を足した値) @test(a_decoded_step_matches_the_plain_step)
/// - 失敗: 変えうる cpu.regs, cpu.fpu, cpu.sse, bus — [`step`] と同じ @test(a_decoded_step_matches_the_plain_step)
#[inline]
pub fn step_inst<B: Bus>(cpu: &mut Cpu, bus: &mut B, inst: crate::inst::Inst) -> Result<Stepped, Exit> {
    if inst.seg != Seg::Flat && cpu.selectors.empty().hit(inst.seg) && touches_segment(cpu, inst) {
        return Err(Exit::Trap(Trap::Protection));
    }
    let eip = cpu.eip;
    let single_step = cpu.flags.any(Flags::TF);
    let mut next = cpu.regs;
    next.eip = eip.wrapping_add(u32::from(inst.len));
    let (mut fpu, mut sse) = (None, None);
    let mut ctx = Ctx { old: cpu, next, fpu: &mut fpu, sse: &mut sse, bus, undefined: 0 };
    let done = ctx.execute(inst.op);
    let (next, undefined) = (ctx.next, ctx.undefined);
    let done = match done {
        Ok(done) => done,
        // #XM は命令の前の状態のまま止まるが、MXCSR の例外のフラグは立つ。MM レジスタを書く変換 (CVTPS2PI など) は、
        // x87 から MMX の状態への移り (TOP と空きの印) を済ませた後で止まる。#XM を起こす命令で x87 の写しを書くのは
        // その移りだけ (SSE の命令は x87 の写しを作らない)。
        Err(Exit::Trap(Trap::SimdError(unmasked))) => {
            if let Some(sse) = sse {
                cpu.sse.set_mxcsr_bits(sse.mxcsr_bits());
            }
            if let Some(fpu) = fpu {
                cpu.fpu = fpu;
            }
            return Err(Exit::Trap(Trap::SimdError(unmasked)));
        }
        Err(Exit::Fault(fault)) => return Err(Exit::Fault(inst.op.reported(fault))),
        Err(exit @ (Exit::Budget | Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_))) => return Err(exit),
    };
    if let Some(store) = done.store
        && let Err(exit) = store.write(bus)
    {
        match done.fault {
            Some(StoreFault::Top) => cpu.fpu.clear_top(),
            Some(StoreFault::Enter) => {
                let _ = cpu.fpu.enter_mmx();
            }
            None => {}
        }
        return Err(exit);
    }
    match done.saved {
        Some(Saved::X87 { addr, layout }) => {
            let (image, len) = x87::image(&cpu.fpu, layout);
            bus.store(addr, image.get(..len).absent(Absent::PastEnd, &image)).map_err(Exit::Fault)?;
        }
        Some(Saved::Fx { addr }) => {
            let image = crate::context::fx_saved(&cpu.fpu, &cpu.sse);
            bus.store(addr, image.get(..crate::context::FX_WRITTEN).absent(Absent::PastEnd, &image)).map_err(Exit::Fault)?;
        }
        None => {}
    }
    cpu.regs = next;
    if let Some(fpu) = fpu {
        cpu.fpu = fpu;
    }
    if let Some(sse) = sse {
        cpu.sse = sse;
    }
    if let Some(trap) = done.after {
        return Err(Exit::Trap(trap));
    }
    if single_step {
        return Err(Exit::Trap(Trap::SingleStep));
    }
    Ok(Stepped { undefined })
}

/// 境界 `gate` に入るか、`budget` 個の命令を完了するか、命令が止まるまで、`decode` で解読して実行する。
pub(super) fn run_decoding<B: Bus>(cpu: &mut Cpu, bus: &mut B, (gate, budget): (Option<Gate>, u64), mut decode: impl FnMut(&mut B, u32) -> Decoded) -> Ran {
    let mut steps = 0u64;
    loop {
        if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            return Ran { exit: Exit::Gate(cpu.eip), steps };
        }
        if steps >= budget {
            return Ran { exit: Exit::Budget, steps };
        }
        let decoded = decode(bus, cpu.eip);
        match step_decoded(cpu, bus, decoded) {
            Ok(_) => steps = steps.saturating_add(1),
            Err(exit) => return Ran { exit, steps: steps.saturating_add(completed(exit)) },
        }
    }
}
