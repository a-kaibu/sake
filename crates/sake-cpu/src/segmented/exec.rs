//! セグメントのあるコードの参照実行器: 命令を一つずつ、[`World`] を通して実行する。
//!
//! # 契約
//!
//! - 一つの命令 (文字列命令では一回の繰り返し) は、完了するか、CPU の状態を何も変えないかのどちらかである。
//! - 命令の触れる範囲がセグメントの外なら例外で、線形番地のメモリ ([`crate::exec::Bus`]) が失敗すればその失敗で
//!   止まり、CPU の状態は命令の前のままである。二度以上積む命令 (PUSHA・ENTER・遠い CALL・割り込み) は、失敗の前に
//!   積んだ分がスタックの先頭より先に残る (80386 の記録と同じ)。

use crate::decode::DecodeError;
use crate::decode::segmented::decode;
use crate::exec::{Access, Bus, Cause, MemFault, Unsupported, fetch, load_value, offset_of, step_inst};
use crate::inst::{AddrSize, Inst, MemRef, Op, Place, Rep, Seg, StrOp, Target, Trap, Value};
use crate::state::{Flags, Reg, RegRef, Regs, Width};
use crate::{alu, exec};

use super::inst::{FarTarget, Port, SegInst, SegOp};
use super::{Exception, Mode, SegCpu, SegReg, Segment, Segments, Touch, World};

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 実行量を使い切った。
    Budget,
    /// CS:EIP が境界 ([`FarGate`]) に入った。値はその位置。
    Gate(u32),
    /// 線形番地のメモリのアクセスが失敗した。CPU の状態は命令の前のまま。
    Memory(MemFault),
    /// CPU の例外。状態は命令の前のまま。
    Exception(Exception),
    /// ソフトウェア割り込み (INT n・INT3・INT1・INTO)。命令は完了していて、CS:EIP は次の命令。
    Interrupt(u8),
    /// TF = 1 で一命令を実行した (#DB、割り込み 1)。命令は完了している。
    SingleStep,
    /// HLT を実行した。命令は完了している。
    Halt,
    /// この実行器が扱わない命令。ゲストの誤りではない。状態は命令の前のまま。
    Unsupported(Unsupported),
    /// RDTSC (2 バイトと接頭辞)。時計は実行器の外にあり、状態は命令の前のまま。
    TimeStamp,
}

/// 実行器から外 (API・BIOS の呼び出し) へ出る境界: 一つのセレクターの中の位置の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FarGate {
    /// CS のセレクター。
    pub selector: u16,
    /// 最初の位置と最後の位置。
    pub offsets: exec::Gate,
}

/// [`run`] の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 止まった理由。
    pub stop: Stop,
    /// 完了した命令の数。
    pub steps: u64,
}

/// セグメントの位置を番地とする [`Bus`]。平らな実行器の命令を、一つのセグメントの中の位置で動かす。
struct Window<'a, W> {
    world: &'a mut W,
    /// オペランドのセグメント。
    data: Segment,
    /// 命令を読む CS。
    code: Segment,
    /// 最後のアクセスをセグメントの上限か権利で拒んだ (線形番地のメモリの失敗と分ける)。
    refused: bool,
}

impl<W: World> Window<'_, W> {
    /// 位置 `offset` から `len` バイトの線形番地。
    ///
    /// # 契約
    /// - 拒む: セグメントが拒めば、拒んだ印を立てて、位置を番地とする `MemFault`
    /// - 後: 線形番地。拒んだ印を消した
    /// - 変える: self.refused
    /// - 失敗: 変えうる self.refused — 拒んだ印
    ///
    /// 篩型で絞らない: 番地は 2^32 で回る値で、添字には使わない
    #[flux_rs::spec(fn(&mut Self, offset: u32, len: usize, access: Access) -> Result<u32, MemFault>)]
    fn linear(&mut self, offset: u32, len: usize, access: Access) -> Result<u32, MemFault> {
        let (segment, touch) = match access {
            Access::Read => (&self.data, Touch::Read),
            Access::Write => (&self.data, Touch::Write),
            Access::Execute => (&self.code, Touch::Execute),
        };
        let linear = match u32::try_from(len) {
            Ok(len) => segment.linear(offset, len, touch),
            Err(_) => None,
        };
        self.refused = linear.is_none();
        linear.ok_or(MemFault { addr: offset, access, cause: Cause::Protection })
    }
}

impl<W: World> Bus for Window<'_, W> {
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let linear = self.linear(addr, out.len(), Access::Read)?;
        self.world.load(linear, out)
    }

    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let linear = self.linear(addr, out.len(), Access::Execute)?;
        self.world.fetch(linear, out)
    }

    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let linear = self.linear(addr, data.len(), Access::Write)?;
        self.world.store(linear, data)
    }
}

/// セグメント `reg` の上限・権利の違反の例外。
///
/// # 契約
/// - 後: SS なら #SS(0)、他は #GP(0)
const fn violation(reg: SegReg) -> Exception {
    match reg {
        SegReg::Ss => Exception::Stack(0),
        SegReg::Es | SegReg::Cs | SegReg::Ds | SegReg::Fs | SegReg::Gs => Exception::Protection(0),
    }
}

/// 平らな実行器が止まった理由を、セグメントのある止まり方にする。
///
/// # 契約
/// - 後: 拒んだ印があればセグメント `reg` の違反、メモリの失敗はそのまま、例外と割り込みは同じ意味の止まり方
const fn stopped(exit: exec::Exit, refused: bool, reg: SegReg) -> Stop {
    match exit {
        exec::Exit::Fault(_) if refused => Stop::Exception(violation(reg)),
        exec::Exit::Fault(fault) => Stop::Memory(fault),
        exec::Exit::Budget => Stop::Budget,
        exec::Exit::Gate(at) => Stop::Gate(at),
        exec::Exit::Unsupported(what) => Stop::Unsupported(what),
        exec::Exit::TimeStamp => Stop::TimeStamp,
        // セグメントのレジスタへの MOV (8E) は [`SegOp::LoadSeg`] に解読される。平らな形で渡された命令は、この CPU には無い。
        exec::Exit::LoadSegment(_) => Stop::Exception(Exception::InvalidOpcode),
        exec::Exit::Trap(trap) => match trap {
            Trap::DivideError(why) => Stop::Exception(Exception::Divide(why)),
            Trap::InvalidOpcode => Stop::Exception(Exception::InvalidOpcode),
            Trap::Privileged | Trap::TooLong | Trap::Protection => Stop::Exception(Exception::Protection(0)),
            Trap::FloatError(pending) => Stop::Exception(Exception::Float(pending)),
            Trap::SimdError(unmasked) => Stop::Exception(Exception::Simd(unmasked)),
            Trap::Breakpoint => Stop::Interrupt(3),
            Trap::Overflow => Stop::Interrupt(4),
            Trap::Interrupt(vector) => Stop::Interrupt(vector),
            Trap::SingleStep => Stop::SingleStep,
        },
    }
}

/// CS:EIP の命令を読んで解読する。
///
/// # 契約
/// - 拒む: 読めなければ `Memory`、CS の上限を超えるか 15 バイトを超えれば #GP、扱わない命令は `Unsupported`、定義されていない命令は #UD
/// - 後: CS:EIP の命令の解読 (既定の幅は CS の `size`)。ゲストのメモリは変えない @test(real_mode_records_match_the_80386)
/// - 変える: なし
pub fn fetch_decode<W: World>(cpu: &SegCpu, world: &mut W) -> Result<SegInst, Stop> {
    let code = cpu.segments.cs;
    let eip = cpu.cpu.eip;
    let mut window = Window { world, data: code, code, refused: false };
    let (bytes, len, fault) = fetch(&mut window, eip);
    // 15 バイトを一度に読めないと一バイトずつ読むので、拒んだ印は最後の一バイトの失敗のもの。
    let refused = window.refused;
    match decode(bytes.get(..crate::u8_to_usize(len)).unwrap_or(&bytes), eip, code.size) {
        Ok(inst) => Ok(inst),
        Err(DecodeError::Short) => Err(match fault {
            Some(fault) if !refused => Stop::Memory(fault),
            Some(_) | None => Stop::Exception(Exception::Protection(0)),
        }),
        Err(DecodeError::TooLong) => Err(Stop::Exception(Exception::Protection(0))),
        Err(DecodeError::Invalid) => Err(Stop::Exception(Exception::InvalidOpcode)),
        Err(DecodeError::Unsupported) => Err(Stop::Unsupported(Unsupported { eip, bytes, len })),
    }
}

/// 命令を一つ (文字列命令では一回の繰り返し) 実行する。返す値は、命令の仕様が値を定めていないフラグのビット。
///
/// # 契約
/// - 拒む: 止まる理由
/// - 後: 命令を一つ実行し (メモリと口へは `world` を通して書く)、次の命令まで割り込みを待たせるか (`holds_interrupts`) を決めた @test(real_mode_records_match_the_80386)
/// - 変える: cpu
/// - 失敗: 変えうる cpu — 割り込み・HLT・一命令ごとのトラップでは命令は完了している。例外・メモリの失敗・扱わない命令では、整数のレジスタとセグメントは命令の前のまま (x87 と SSE は [`crate::exec::step`] と同じ) @test(refused_accesses_change_nothing)
pub fn step<W: World>(cpu: &mut SegCpu, world: &mut W) -> Result<exec::Stepped, Stop> {
    let inst = fetch_decode(cpu, world)?;
    let next = cpu.cpu.eip.wrapping_add(crate::u8_to_u32(inst.len));
    if let SegOp::Flat(op) = inst.op {
        return flat(cpu, world, inst, op);
    }
    let traps = cpu.cpu.flags.any(Flags::TF);
    let mut regs = cpu.cpu.regs;
    regs.eip = next;
    let mut run = Run { old: cpu, regs, segments: cpu.segments, world, segment: inst.segment, undefined: 0 };
    let after = run.execute(inst.op)?;
    let (regs, segments, undefined) = (run.regs, run.segments, run.undefined);
    let holds = match after {
        After::Next | After::Stop(_) => false,
        After::Held => true,
        // STI は、割り込みを禁じていたときだけ次の一命令を待たせる。
        After::Enabled => !cpu.cpu.flags.any(Flags::IF),
    };
    cpu.cpu.regs = regs;
    cpu.segments = segments;
    cpu.holds_interrupts = holds;
    match after {
        After::Stop(stop) => Err(stop),
        // SS を書いた命令の後では、一命令ごとのトラップも次の命令まで待つ。
        After::Next | After::Enabled if traps => Err(Stop::SingleStep),
        After::Next | After::Held | After::Enabled => Ok(exec::Stepped { undefined }),
    }
}

/// 平らな実行器と同じ意味の命令 `op` を、オペランドのセグメントの中で実行する。
///
/// # 契約
/// - 拒む: 止まる理由
/// - 後: 命令を一つ実行した。実モードの x87 の命令とデータの番地 (FIP・FDP) は線形番地で覚え、環境の形も実モードのもの @test(real_mode_x87_remembers_linear_addresses)
/// - 変える: cpu
/// - 失敗: 変えうる cpu — [`step`] と同じ
fn flat<W: World>(cpu: &mut SegCpu, world: &mut W, inst: SegInst, op: Op) -> Result<exec::Stepped, Stop> {
    let real = matches!(world.mode(), Mode::Real);
    let data = *cpu.segments.get(inst.segment);
    let code = cpu.segments.cs;
    let at = cpu.cpu.eip;
    let op = if let Op::X87(x87) = op
        && real
    {
        Op::X87(x87.in_real_mode())
    } else {
        op
    };
    let mut window = Window { world, data, code, refused: false };
    let done = step_inst(&mut cpu.cpu, &mut window, Inst { len: inst.len, op, atomicity: inst.atomicity, seg: Seg::Flat });
    let refused = window.refused;
    let done = done.map_err(|exit| stopped(exit, refused, inst.segment));
    if completed(&done) {
        cpu.holds_interrupts = false;
        if let Op::X87(x87) = op
            && real
            && !x87.control()
        {
            cpu.cpu.fpu.last_ip = code.base.wrapping_add(at);
            // データの番地は、この命令が隠していない例外を起こしたときだけ書かれる。
            if cpu.cpu.fpu.pending() && exec::x87::memory(x87).is_some() {
                cpu.cpu.fpu.last_data = cpu.cpu.fpu.last_data.wrapping_add(data.base);
            }
        }
    }
    done
}

/// [`step`] の結果で、命令が完了したか。
///
/// # 契約
/// - 後: 完了したか、完了した後の止まり方 (割り込み・一命令ごとのトラップ・HLT) なら `true`
const fn completed(done: &Result<exec::Stepped, Stop>) -> bool {
    match done {
        Ok(_) | Err(Stop::Interrupt(_) | Stop::SingleStep | Stop::Halt) => true,
        Err(Stop::Budget | Stop::Gate(_) | Stop::Memory(_) | Stop::Exception(_) | Stop::Unsupported(_) | Stop::TimeStamp) => false,
    }
}

/// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。`gate` があれば、CS:EIP がその範囲に入った時点で、
/// その命令を読まずに止まる。
///
/// # 契約
/// - 後: 境界に入るか、`budget` 個の命令を完了するか、命令が止まるまで実行し (メモリと口へは `world` を通して書く)、止まった理由と完了した命令の数 @test(a_far_call_into_the_gate_stops_before_running_it)
/// - 変える: cpu
///
/// 篩型で絞らない: 実行量は全ての値を受け付け、完了の数は飽和して数える
#[flux_rs::spec(fn(&mut SegCpu, &mut W, Option<FarGate>, u64) -> Ran)]
pub fn run<W: World>(cpu: &mut SegCpu, world: &mut W, gate: Option<FarGate>, budget: u64) -> Ran {
    let mut steps = 0u64;
    loop {
        let eip = cpu.cpu.eip;
        if gate.is_some_and(|gate| gate.selector == cpu.segments.cs.selector && gate.offsets.contains(eip)) {
            return Ran { stop: Stop::Gate(eip), steps };
        }
        if steps >= budget {
            return Ran { stop: Stop::Budget, steps };
        }
        let done = step(cpu, world);
        if completed(&done) {
            steps = steps.saturating_add(1);
        }
        if let Err(stop) = done {
            return Ran { stop, steps };
        }
    }
}

/// 実モードの割り込み `vector` を届ける: フラグ・CS・IP を 16 ビットで積み、線形番地 0 からの表の番地へ移る。
/// ソフトウェア割り込み・例外・外からの割り込みのどれにも使う。
///
/// # 契約
/// - 拒む: スタックの上限を超えれば #SS、表かスタックのメモリが失敗すれば `Memory`、表の指す番地が読み込めなければその例外
/// - 後: FLAGS・CS・IP を積み、IF と TF を落とし、線形番地 `vector` × 4 の位置とセレクターへ移る @test(real_mode_records_match_the_80386)
/// - 変える: cpu, world
/// - 失敗: 変えうる world — 失敗の前に積んだ分がスタックの先頭より先に残る。CPU の状態は変えない @test(refused_accesses_change_nothing)
///
/// 篩型で絞らない: 割り込みの番号は 256 の全ての値
#[flux_rs::spec(fn(&mut SegCpu, &mut W, u8) -> Result<(), Stop>)]
pub fn deliver_real<W: World>(cpu: &mut SegCpu, world: &mut W, vector: u8) -> Result<(), Stop> {
    let mut entry = [0u8; 4];
    world.load(crate::u8_to_u32(vector) * 4, &mut entry).map_err(Stop::Memory)?;
    let [b0, b1, b2, b3] = entry;
    let mut run = Run { old: cpu, regs: cpu.cpu.regs, segments: cpu.segments, world, segment: SegReg::Ss, undefined: 0 };
    run.push(Width::W16, cpu.cpu.flags.pushed())?;
    run.push(Width::W16, crate::u16_to_u32(cpu.segments.cs.selector))?;
    run.push(Width::W16, cpu.cpu.eip)?;
    run.transfer(u16::from_le_bytes([b2, b3]), crate::u16_to_u32(u16::from_le_bytes([b0, b1])))?;
    let (mut regs, segments) = (run.regs, run.segments);
    regs.flags = regs.flags.with(Flags::IF, 0).with(Flags::TF, 0);
    cpu.cpu.regs = regs;
    cpu.segments = segments;
    cpu.holds_interrupts = false;
    Ok(())
}

/// 命令を終えた後。
#[derive(Clone, Copy)]
enum After {
    /// 次の命令へ。
    Next,
    /// SS を書いた。次の命令まで割り込みと一命令ごとのトラップを待たせる。
    Held,
    /// IF を立てた (STI)。
    Enabled,
    /// 命令を完了して止まる。
    Stop(Stop),
}

/// 一つの命令の実行の文脈。`old` は命令の前の状態、`regs` と `segments` は命令の後の状態になる写し。
struct Run<'a, W> {
    old: &'a SegCpu,
    regs: Regs,
    segments: Segments,
    world: &'a mut W,
    /// オペランドのセグメント。
    segment: SegReg,
    undefined: u32,
}

mod far;
mod memory;
mod shaped;
mod stack;
