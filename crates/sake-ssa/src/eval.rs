//! ブロックの実行: 参照実行器 (sake-cpu の `exec::step`) を命令の数だけ動かしたのと同じ止まり方。
//!
//! 作用を順に行い、値はそれが決まる時 ([`Block::times`]) に計算する。作用が失敗したら、その命令の
//! 前の状態 (直前の statepoint) で止まる。命令の書き込みは命令の最後にあるので、失敗した命令は
//! メモリを変えない。
//!
//! 命令がブロック自身の命令のバイトを書き換えたら (書き込み先がブロックの範囲に重なるか、
//! 別名を含めて呼び出し側の `rewritten` が書き換わったと答えたら)、その命令の後で止まり
//! [`Ran::rewritten`] を立てる。残りの命令は古いバイトから作ったものなので実行しない。呼び出し側は
//! 止まった所から持ち上げ直す。

use alloc::vec::Vec;

use sake_cpu::alu::Update;
use sake_cpu::exec::{Bus, MemFault, fetch_decode};
use sake_cpu::inst::Trap;
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::sse::{Binary, Lanes as FloatLanes};
use sake_cpu::sse::Sse;
use sake_cpu::{Cpu, Flags, Reg, Width};

use crate::ir::vector::Datum;
use crate::ir::{Block, Effect, Float, Input, Lanes, Node, State, Unit, Value, V128};
use crate::isa::{Isa, Word, X86};

pub mod wide;
mod x87;

/// 命令が完了しなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// メモリのアクセスが失敗した。
    Memory(MemFault),
    /// 命令が CPU の例外になった (#DE・#XM)。
    Trap(Trap),
}

/// 実行の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 完了した命令の数。
    pub steps: usize,
    /// 止まったときの状態。
    pub cpu: Cpu,
    /// 命令が完了しなかったなら、その理由。
    pub fault: Option<Fault>,
    /// 最後に完了した命令がブロックの命令のバイトを書き換えたので、そこで止まった。
    pub rewritten: bool,
}

/// 実行しなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 値の番号の約束 ([`Block::well_formed`]) が成り立たない。
    Malformed,
    /// EIP がブロックの最初のアドレスでない。
    Elsewhere,
    /// TF が立っている (一命令ごとに止まる。ブロックは TF = 0 のときだけ使う)。
    SingleStep,
    /// 約束 ([`Block::well_formed`]) を確かめた後で、値・作用の番号がブロックの外を指した (内部の不変条件の
    /// 違反。作用を行った後に起こりうるので、ブロックの実行は止めて誤りとして扱う)。
    Broken,
    /// 命令の遅延したフラグ ([`crate::ir::Lazy`]) が、その statepoint の EFLAGS の値と違う (持ち上げか変換の
    /// 誤り。作用を行った後に起こりうるので、誤りとして扱う)。
    Lazy,
}

/// 約束を確かめた後の、内部の不変条件の違反 ([`Refused::Broken`])。
pub(crate) const BROKEN: Refused = Refused::Broken;

/// 値を計算する機械: 決まる時の順に並べた値を、作用を行いながら計算する。
pub(crate) struct Machine<'a, M: Isa> {
    block: &'a Block<M>,
    values: Vec<Datum<M::Word>>,
    loaded: Vec<Datum<M::Word>>,
    order: Vec<usize>,
    times: Vec<u32>,
    cursor: usize,
}

impl<M: Isa> Machine<'_, M> {
    /// # 契約
    /// - 拒む: 約束の成り立たないブロックなら `Malformed`
    /// - 後: まだ何も計算していない機械
    pub(crate) fn new(block: &Block<M>) -> Result<Machine<'_, M>, Refused> {
        if !block.well_formed() {
            return Err(Refused::Malformed);
        }
        let (order, times) = block.schedule().ok_or(Refused::Malformed)?;
        let zero = Datum::Word(M::Word::from(0));
        Ok(Machine { block, values: alloc::vec![zero; block.nodes.len()], loaded: alloc::vec![zero; block.effects.len()], order, times, cursor: 0 })
    }

    /// 作用 `at` が返した値を覚える。
    ///
    /// # 契約
    /// - 拒む: 作用の番号がブロックの外なら `Broken`
    /// - 後: 作用 `at` の読み出しの値が `value`
    /// - 変える: self.loaded
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と値はどの値でも (外なら拒む)
    #[flux_rs::spec(fn(&mut Self, u32, _) -> Result<(), Refused>)]
    pub(crate) fn loaded(&mut self, at: u32, value: Datum<M::Word>) -> Result<(), Refused> {
        *self.loaded.get_mut(crate::ir::position(at)).ok_or(BROKEN)? = value;
        Ok(())
    }

    /// # 契約
    /// - 拒む: 値の番号がブロックの外なら `Broken` (new が先に確かめた約束の後なので、内部の不変条件の違反)
    /// - 後: 値 `value` の計算した値 (まだ計算していなければ 0)
    pub(crate) fn value(&self, value: Value) -> Result<M::Word, Refused> {
        match self.values.get(value.index()) {
            Some(Datum::Word(word)) => Ok(*word),
            Some(Datum::Vector(_)) | None => Err(BROKEN),
        }
    }

    /// 計算してある 128 ビットの値。
    ///
    /// # 契約
    /// - 拒む: 番号が表の外か、一語の値なら `Broken`
    /// - 後: 計算してある値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Self, V128) -> Result<u128, Refused>)]
    pub(crate) fn vector(&self, value: V128) -> Result<u128, Refused> {
        match self.values.get(value.0.index()) {
            Some(Datum::Vector(vector)) => Ok(*vector),
            Some(Datum::Word(_)) | None => Err(BROKEN),
        }
    }

    /// 時 `time` までに決まる値を計算する。入口の状態の値は `input` が答える。
    ///
    /// # 契約
    /// - 拒む: 値の番号か作用の番号がブロックの外なら `Broken` (new が先に確かめた約束の後なので、内部の不変条件の違反)
    /// - 後: 決まる時が `time` 以下の値を、並べた順に計算する
    /// - 変える: self.cursor, self.values
    /// - 失敗: 変えうる self.cursor, self.values — 途中まで計算した値。呼び出し側は Broken を返すとき機械を捨てる
    ///
    /// 篩型で絞らない: 時はどの値でも (その時までに決まる値を計算するだけ)
    #[flux_rs::spec(fn<F>(&mut Self, u32, F) -> Result<(), Refused>)]
    pub(crate) fn compute<F: Fn(M::Input) -> Datum<M::Word>>(&mut self, time: u32, input: F) -> Result<(), Refused> {
        while let Some(&at) = self.order.get(self.cursor) {
            if self.times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            let node = self.block.nodes.get(at).copied().ok_or(BROKEN)?;
            let value = match node {
                Node::Const(value) => Datum::Word(value),
                Node::Input(name) => input(name),
                Node::Load(effect) => self.loaded.get(effect.index()).copied().ok_or(BROKEN)?,
                Node::Bin(op, a, b) => Datum::Word(op.apply(self.value(a)?, self.value(b)?)),
                Node::Un(op, a) => Datum::Word(op.apply(self.value(a)?)),
                Node::Select(c, a, b) => Datum::Word(self.value(if self.value(c)? == M::Word::from(0) { b } else { a })?),
                Node::Wide(op, hi, lo, divisor) => Datum::Word(op.apply(self.value(hi)?, self.value(lo)?, self.value(divisor)?)),
                Node::Packed(op) => {
                    let long = |value: Value| {
                        self.values.get(value.index()).map(|datum| match *datum {
                            Datum::Word(word) => Datum::Word(word.long()),
                            Datum::Vector(vector) => Datum::Vector(vector),
                        })
                    };
                    match op.apply(long).ok_or(BROKEN)? {
                        Datum::Word(word) => Datum::Word(M::Word::truncate(u128::from(word))),
                        Datum::Vector(vector) => Datum::Vector(vector),
                    }
                }
            };
            *self.values.get_mut(at).ok_or(BROKEN)? = value;
            self.cursor = self.cursor.saturating_add(1);
        }
        Ok(())
    }
}

impl Machine<'_, X86> {
    /// # 契約
    /// - 拒む: 値の番号がブロックの外なら `Broken`
    /// - 後: 四つの値を下位の欄から並べた 128 ビット
    ///
    /// 篩型で絞らない: 計算した値はどの値でも (ブロックの意味そのもの)
    #[flux_rs::spec(fn(&Self, [Value; 4]) -> Result<u128, Refused>)]
    fn whole(&self, [a, b, c, d]: [Value; 4]) -> Result<u128, Refused> {
        Ok(u128::from(quad(self.value(a)?, self.value(b)?)) | (u128::from(quad(self.value(c)?, self.value(d)?)) << 64))
    }
}

/// 32 ビットの x86 の入口の状態 `cpu` の値。
///
/// # 契約
/// - 後: `input` の `cpu` での値
///
/// 篩型で絞らない: 状態の値はどの値でも
#[flux_rs::spec(fn(&Cpu, Input) -> u32)]
fn entry(cpu: &Cpu, input: Input) -> u32 {
    match input {
        Input::Reg(reg) => cpu.reg(reg),
        Input::Flags => cpu.flags.bits(),
        Input::FsBase => cpu.fs_base,
        Input::GsBase => cpu.gs_base,
    }
}

/// # 契約
/// - 拒む: 値の番号がブロックの外なら `Broken` (eval_watched が先に確かめた約束の後なので、内部の不変条件の違反)
/// - 後: 入口の状態のレジスタ・EFLAGS・EIP を `state` の値に、SSE の状態を `sse`、x87 の状態を `fpu` にした状態
fn cpu_after(machine: &Machine<'_, X86>, entry: &Cpu, state: State, sse: Sse, fpu: Fpu) -> Result<Cpu, Refused> {
    let mut cpu = *entry;
    cpu.sse = sse;
    cpu.fpu = fpu;
    for (reg, value) in Reg::ALL.into_iter().zip(state.regs) {
        cpu.set_reg(reg, machine.value(value)?);
    }
    cpu.flags = Flags::from_bits(machine.value(state.flags)?);
    cpu.eip = machine.value(state.eip)?;
    Ok(cpu)
}

/// # 契約
/// - 後: 幅 `width` のバイト数 @flux
#[flux_rs::spec(fn(Width[@w]) -> usize[if w == Width::W8 { 1 } else if w == Width::W16 { 2 } else { 4 }])]
const fn bytes(width: Width) -> usize {
    match width {
        Width::W8 => 1,
        Width::W16 => 2,
        Width::W32 => 4,
    }
}

/// 書き込み `addr`・`len` がブロックの命令の範囲 `start..end` に重なるか。
///
/// # 契約
/// - 後: `addr` から `len` バイトの書き込みがブロックの命令の範囲に重なるか
///
/// 篩型で絞らない: 番地と長さはどの値でも (saturating の足し算で桁あふれを防いであり、全ての値で意味を持つ)
#[flux_rs::spec(fn(&Block, u32, usize) -> bool)]
fn overlaps(block: &Block, addr: u32, len: usize) -> bool {
    let (start, end) = (u64::from(block.start), u64::from(block.end));
    let first = u64::from(addr);
    // 64 ビットに収まらない長さは、番地の空間の終わりまで届く。
    let Ok(len) = u64::try_from(len) else { return first < end };
    first < end && start < first.saturating_add(len)
}

/// 二つの 32 ビットの値を下位・上位とした 64 ビット。
///
/// # 契約
/// - 後: (`high` << 32) | `low`
///
/// 篩型で絞らない: 値の並びはどの値でも (ビットの連結は全ての組で定義できる)
#[flux_rs::spec(fn(u32, u32) -> u64)]
fn quad(low: u32, high: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

/// x87 の状態: 命令の前の状態と、命令の中の x87 の作用が作った命令の後の状態 (命令の最後の作用の後で決まる)。
struct X87State {
    /// 完了した命令の後の状態。
    now: Fpu,
    /// この命令の x87 の作用が作った状態。
    pending: Option<Fpu>,
    /// この命令の x87 の作用がメモリへ書いた番地とバイト数。
    stored: Option<(u32, usize)>,
}

/// 作用を行う。読み出しなら読んだ値。
///
/// # 契約
/// - 拒む: 番地か値の番号がブロックの外なら `Broken` (eval_watched が先に確かめた約束の後なので、内部の不変条件の違反)
/// - 後: 作用 `effect` を `bus` と SSE の状態 `sse`・x87 の状態 `x87` で行った結果 (読み出し・XMM の欄・整数への変換・値を返す x87 の命令なら値、他の成功は 0、Bus の失敗か起きた例外)
/// - 変える: bus, sse, wide, x87
/// - 失敗: 変えうる sse, wide, x87.now — 広い読み出しの途中で失敗すると読めたバイトが残る。#XM では MXCSR の例外のフラグが立つ (参照実行器と同じ)。メモリへ書けなかった MMX の命令は TOP を 0 にする。他は何も変えない
///
/// 篩型で絞らない: 作用はどの値でも (約束を外で確かめた後で、読み書きは Bus が拒む)
#[flux_rs::spec(fn<B>(&Machine<X86>, &Cpu, &mut B, &mut Sse, &mut X87State, &mut [u8; 16], Effect) -> Result<Result<u32, Fault>, Refused>)]
fn perform<B: Bus>(machine: &Machine<'_, X86>, entry: &Cpu, bus: &mut B, sse: &mut Sse, x87: &mut X87State, wide: &mut [u8; 16], effect: Effect) -> Result<Result<u32, Fault>, Refused> {
    let mut four = [0u8; 4];
    let simd = |raised| Fault::Trap(Trap::SimdError(raised));
    Ok(match effect {
        Effect::Load { width, addr } => {
            let out = four.get_mut(..bytes(width)).ok_or(BROKEN)?;
            bus.load(machine.value(addr)?, out).map(|()| u32::from_le_bytes(four)).map_err(Fault::Memory)
        }
        Effect::Store { width, addr, value } => {
            four = machine.value(value)?.to_le_bytes();
            let data = four.get(..bytes(width)).ok_or(BROKEN)?;
            bus.store(machine.value(addr)?, data).map(|()| 0).map_err(Fault::Memory)
        }
        Effect::LoadWide { addr, span } => {
            let out = wide.get_mut(..usize::try_from(span.bytes()).map_err(|_| BROKEN)?).ok_or(BROKEN)?;
            bus.load(machine.value(addr)?, out).map(|()| 0).map_err(Fault::Memory)
        }
        // すぐ前の広い読み出しが `wide` に読んだ欄 (Block::well_formed が確かめた)。
        Effect::LoadLane { of: _, lane } => {
            let at = usize::from(lane).saturating_mul(4);
            let bytes = wide.get(at..at.saturating_add(4)).ok_or(BROKEN)?;
            Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| BROKEN)?))
        }
        Effect::StoreWide { addr, chunk } => {
            let mut sixteen = [[0u8; 4]; 4];
            for (lane, bytes) in chunk.lanes().iter().zip(sixteen.iter_mut()) {
                *bytes = machine.value(*lane)?.to_le_bytes();
            }
            let sixteen = sixteen.as_flattened();
            let data = sixteen.get(..usize::try_from(chunk.span().bytes()).map_err(|_| BROKEN)?).ok_or(BROKEN)?;
            bus.store(machine.value(addr)?, data).map(|()| 0).map_err(Fault::Memory)
        }
        Effect::Trap { when, trap } => {
            if machine.value(when)? == 0 {
                Ok(0)
            } else {
                Err(Fault::Trap(trap))
            }
        }
        Effect::XmmLoad { xmm, lane } => Ok(u32::try_from((sse.reg(xmm) >> ((lane % 4) << 5)) & 0xFFFF_FFFF).map_err(|_| BROKEN)?),
        Effect::XmmStore { xmm, lane, value } => {
            let shift = (lane % 4) << 5;
            let cleared = sse.reg(xmm) & !(u128::from(u32::MAX) << shift);
            sse.set_xmm(xmm, cleared | (u128::from(machine.value(value)?) << shift));
            Ok(0)
        }
        Effect::Float(Float::Scalar { op, size, dst, low, high }) => sse.binary(Binary::Float(op.op(), FloatLanes::scalar(size)), dst, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(|()| 0).map_err(simd),
        Effect::Mxcsr => Ok(sse.mxcsr()),
        Effect::Float(Float::FromInts { dst, values: [low, high] }) => {
            sse.from_ints(dst, [machine.value(low)?, machine.value(high)?]);
            Ok(0)
        }
        Effect::Float(Float::FromInt { size, dst, value }) => sse.from_int(size, dst, machine.value(value)?).map(|()| 0).map_err(simd),
        Effect::Float(Float::ToInt { size, truncate, low, high }) => sse.to_int(size, truncate, quad(machine.value(low)?, machine.value(high)?)).map_err(simd),
        Effect::Float(Float::CompareFlags { size, signaling, a, low, high }) => sse.compare_flags(size, signaling, a, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(Update::value).map_err(simd),
        Effect::Float(Float::Resize { from, dst, low, high }) => sse.binary(Binary::Resize(from), dst, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(|()| 0).map_err(simd),
        Effect::Float(Float::Shift { op, lane, dst, count: [low, high] }) => sse.binary(Binary::Shift(op, lane), dst, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(|()| 0).map_err(simd),
        Effect::Float(Float::Packed { op, size, dst, src }) => sse.binary(Binary::Float(op.op(), FloatLanes::packed(size)), dst, machine.whole(src)?).map(|()| 0).map_err(simd),
        Effect::Float(Float::Vector { op, dst, src }) => sse.binary(op.binary(), dst, machine.whole(src)?).map(|()| 0).map_err(simd),
        Effect::X87Wait => {
            if x87.now.pending() {
                Err(Fault::Trap(Trap::FloatError(x87.now.pending_error())))
            } else {
                Ok(0)
            }
        }
        Effect::X87(step) => {
            let [low, high, top] = step.src;
            let src = [machine.value(low)?, machine.value(high)?, machine.value(top)?];
            match x87::compute(bus, step, entry, x87.now, machine.value(step.flags)?, src, machine.value(step.offset)?).map_err(|()| BROKEN)? {
                Ok(computed) => {
                    let data = computed.written.get(..computed.len).ok_or(BROKEN)?;
                    let addr = machine.value(step.addr)?;
                    if !data.is_empty()
                        && let Err(fault) = bus.store(addr, data)
                    {
                        // 書けなかった MMX の命令は TOP だけを 0 にする (参照実行器の StoreFault::Top)。
                        if matches!(step.op, Unit::Mmx(_)) {
                            x87.now.clear_top();
                        }
                        return Ok(Err(Fault::Memory(fault)));
                    }
                    x87.stored = (!data.is_empty()).then_some((addr, data.len()));
                    x87.pending = Some(computed.fpu);
                    Ok(computed.value)
                }
                Err(trap) => Err(Fault::Trap(trap)),
            }
        }
    })
}

/// `cpu` からブロックを実行する。メモリは `bus` を通して読み書きする。ブロックの命令の範囲への
/// 書き込みで止まる (別名は見ない。見るなら [`eval_watched`])。
///
/// # Errors
///
/// 約束の成り立たないブロック、EIP が違う、TF が立っているなら [`Refused`] (何も変えない)。
///
/// # 契約
/// - 拒む: 約束の成り立たないブロックは `Malformed`、EIP がブロックの先頭でなければ `Elsewhere`、TF が立っていれば `SingleStep`。確かめた約束の後で番号が外れれば `Broken` (内部の不変条件の違反)、命令の遅延したフラグが statepoint の EFLAGS と違えば `Lazy`
/// - 後: 参照実行器をブロックの命令の数だけ動かしたのと同じ止まり方 (作用の失敗と例外ではその命令の前、ブロックの命令の範囲への書き込みではその命令の後) @test(lifted_blocks_and_their_rewrites_match_the_reference)
/// - 変える: bus
/// - 失敗: 変えうる bus — 書く前に確かめる拒み (Malformed・Elsewhere・SingleStep) は何も変えない @test(malformed_blocks_are_refused)。Lazy と Broken は、その命令までの書き込みを済ませている @test(lazy_flags_describe_the_statepoints)
pub fn eval<B: Bus>(block: &Block, cpu: &Cpu, bus: &mut B) -> Result<Ran, Refused> {
    eval_watched(block, cpu, bus, |_| false)
}

/// [`eval`] と同じ。加えて、書き込みのたびに `rewritten(bus)` を問い、真ならブロックの命令が
/// (別名から) 書き換わったとしてその命令の後で止まる。
///
/// # Errors
///
/// [`eval`] と同じ。
///
/// # 契約
/// - 拒む: eval と同じ
/// - 後: eval と同じ。加えて書き込みのたびに `rewritten(bus)` が真なら、その命令の後で止まり rewritten を立てる @test(a_write_through_an_alias_is_seen_by_the_watch) @test(a_block_that_rewrites_its_own_code_stops_after_the_write)
/// - 変える: bus
/// - 失敗: 変えうる bus — 書く前に確かめる拒み (Malformed・Elsewhere・SingleStep) は何も変えない @test(malformed_blocks_are_refused)。Lazy と Broken は、その命令までの書き込みを済ませている @test(lazy_flags_describe_the_statepoints)
pub fn eval_watched<B: Bus>(block: &Block, cpu: &Cpu, bus: &mut B, rewritten: impl Fn(&B) -> bool) -> Result<Ran, Refused> {
    let mut machine = Machine::new(block)?;
    if cpu.eip != block.start {
        return Err(Refused::Elsewhere);
    }
    if cpu.flags.any(Flags::TF) {
        return Err(Refused::SingleStep);
    }
    let mut now = *cpu;
    let mut sse = cpu.sse;
    let mut x87 = X87State { now: cpu.fpu, pending: None, stored: None };
    let mut wide = [0u8; 16];
    for (done, step) in block.steps.iter().enumerate() {
        let mut changed = false;
        for k in step.range() {
            machine.compute(k, |input| Datum::Word(entry(cpu, input)))?;
            let at = usize::try_from(k).map_err(|_| BROKEN)?;
            let effect = block.effect(at).ok_or(BROKEN)?;
            match perform(&machine, cpu, bus, &mut sse, &mut x87, &mut wide, effect)? {
                Ok(value) => machine.loaded(k, Datum::Word(value))?,
                Err(Fault::Memory(fault)) => {
                    let fault = fetch_decode(bus, now.eip).map_or(fault, |inst| inst.op.reported(fault));
                    return Ok(Ran { steps: done, cpu: Cpu { fpu: x87.now, ..now }, fault: Some(Fault::Memory(fault)), rewritten: false });
                }
                // #XM は MXCSR の例外のフラグを残す (命令の中で書く作用は止まりうる作用より後なので、XMM は命令の前のまま)。
                Err(Fault::Trap(trap @ Trap::SimdError(_))) => return Ok(Ran { steps: done, cpu: Cpu { sse, ..now }, fault: Some(Fault::Trap(trap)), rewritten: false }),
                Err(Fault::Trap(trap)) => return Ok(Ran { steps: done, cpu: now, fault: Some(Fault::Trap(trap)), rewritten: false }),
            }
            let written = match effect {
                Effect::Store { width, addr, value: _ } => Some((addr, bytes(width))),
                Effect::StoreWide { addr, chunk } => Some((addr, usize::try_from(chunk.span().bytes()).map_err(|_| BROKEN)?)),
                Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => None,
            };
            if let Some((addr, len)) = written {
                changed = changed || overlaps(block, machine.value(addr)?, len) || rewritten(bus);
            }
            if let Some((addr, len)) = x87.stored.take() {
                changed = changed || overlaps(block, addr, len) || rewritten(bus);
            }
        }
        machine.compute(step.range().end, |input| Datum::Word(entry(cpu, input)))?;
        // 命令の x87 の作用が作った状態は、命令の最後の作用の後で決まる。
        if let Some(fpu) = x87.pending.take() {
            x87.now = fpu;
        }
        now = cpu_after(&machine, cpu, step.after(), sse, x87.now)?;
        if let Some(lazy) = step.lazy()
            && lazy.op.apply(machine.value(lazy.a)?, machine.value(lazy.b)?, machine.value(lazy.prior)?) != now.flags.bits()
        {
            return Err(Refused::Lazy);
        }
        if changed {
            return Ok(Ran { steps: done.saturating_add(1), cpu: now, fault: None, rewritten: true });
        }
    }
    Ok(Ran { steps: block.steps.len(), cpu: now, fault: None, rewritten: false })
}
