//! 参照実行器: 命令を一つずつ、明示的なメモリアクセス ([`Bus`]) を通して実行する。
//!
//! # 契約
//!
//! - 一つの命令は、完了するか、状態を何も変えないかのどちらかである。fault や例外を返したとき、CPU の状態と
//!   メモリは命令の前のままである。
//! - 一つの命令がメモリへ書くのは一度だけで、他の全ての読み出しと計算の後である。レジスタは、書き込みが
//!   成功した後に変える。
//! - 実行量の単位は命令一つ。翻訳の区切りや最適化で変わらない。

use crate::decode::decode;
use crate::fp::{Control, Status};
use crate::inst::{Inst, System, SystemRegister, WritableRegister};
use crate::state::{Cpu, Gpr, Nzcv, Size, untagged};
use sake_isa::{Addr64, Bus, Gate, MemFault, Interpreted};

pub(crate) mod data;
mod arrange;
mod float;
mod memory;
mod vector;
mod vector_memory;

/// 時計の一秒あたりの刻み (`CNTFRQ_EL0`)。[`Exit::Counter`] に答える値はこの刻みで数える。
pub const COUNTER_HZ: u64 = 1_000_000_000;

/// 命令とデータのキャッシュの行と、DC ZVA が 0 にする塊の大きさ (バイト)。
pub const LINE: u64 = 64;

/// `CTR_EL0`: 行はどちらも 64 バイト。コードを書いた後は、DC CVAU と IC IVAU の両方が要ると名乗る
/// (要らないと名乗ると、利用者のコードは書き換えを知らせなくなる)。
const CACHE_TYPE: u64 = 0x8444_C004;

/// `DCZID_EL0`: DC ZVA は使えて、大きさは 2^4 語 (64 バイト)。
const ZERO_BLOCK: u64 = 4;

/// CPU の例外。どれも状態は命令の前のままである。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    /// この CPU に無いか、EL0 で使えない命令。値はその語。
    Undefined(u32),
    /// BRK。値は命令の中の番号。
    Breakpoint(u16),
    /// PC が 4 の倍数でない。
    PcAlignment,
    /// SP を番地に使ったが、16 の倍数でない。
    StackAlignment,
    /// 排他・順序つき・一つの単位としてのアクセスの番地が、大きさの倍数でない。
    DataAlignment(Addr64),
}

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// 実行量を使い切った。
    Budget,
    /// PC が境界の範囲 ([`Gate`]) に入った。値はそのアドレス。
    Gate(Addr64),
    /// メモリアクセスが失敗した。状態は命令の前のままである。
    Fault(MemFault<Addr64>),
    /// CPU の例外。
    Trap(Trap),
    /// SVC が OS を呼んだ。値は命令の中の番号。命令は完了していて、PC は次の命令を指す。
    SupervisorCall(u16),
    /// 時計を読む命令に当たった。時計は実行器の外にあるので、状態は命令の前のままで、実行の統括が
    /// [`Cpu::answer_counter`] で値を渡して先へ進める。値は書き込み先。
    Counter(Gpr),
    /// 利用者のコードが、この番地から [`LINE`] バイトのコードを書き換えたと知らせた (IC IVAU)。命令は完了している。
    /// 翻訳したコードを持つ側は、その範囲を捨ててから続ける。
    InvalidateCode(Addr64),
}

/// [`run`] の結果。
pub type Ran = sake_isa::Ran<Exit>;

/// 番地 `pc` の命令を読んで解読する。
///
/// # 契約
/// - 拒む: `pc` が 4 の倍数でなければ `PcAlignment`、読めなければ `Fault`、この CPU に無い命令なら `Undefined`
/// - 後: 番地 `pc` の命令 @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない) @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
///
/// 篩型で絞らない: 番地はどの値でも (揃っていなければ拒む)
#[flux_rs::spec(fn(&mut B, u64) -> Result<Inst, Exit>)]
pub fn fetch_decode<B: Bus<Addr64>>(bus: &mut B, pc: u64) -> Result<Inst, Exit> {
    if !pc.is_multiple_of(4) {
        return Err(Exit::Trap(Trap::PcAlignment));
    }
    let mut word = [0; 4];
    bus.fetch(Addr64::new(pc), &mut word).map_err(Exit::Fault)?;
    let word = u32::from_le_bytes(word);
    decode(word).ok_or(Exit::Trap(Trap::Undefined(word)))
}

/// 命令を一つ実行する。
///
/// # 契約
/// - 拒む: 止まる理由があればそれ (`Budget` と `Gate` は返さない)
/// - 後: 命令一つ分の状態の変化 @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
/// - 変える: cpu, bus
/// - 失敗: 変えうる cpu, bus — `SupervisorCall` と `InvalidateCode` は命令が完了した後の状態で、他は CPU もゲストのメモリも変えない @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
#[flux_rs::spec(fn(&mut Cpu, &mut B) -> Result<(), Exit>)]
pub fn step<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B) -> Result<(), Exit> {
    let inst = fetch_decode(bus, cpu.pc)?;
    step_inst(cpu, bus, inst)
}

/// 今の番地の命令 `inst` を実行する。
///
/// # 契約
/// - 前: `inst` は今の番地の命令の解読 ([`fetch_decode`]) @caller
/// - 拒む: 止まる理由があればそれ (`Budget` と `Gate` は返さない)
/// - 後: 命令一つ分の状態の変化 @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
/// - 変える: cpu, bus
/// - 失敗: 変えうる cpu, bus — [`step`] と同じ @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
#[flux_rs::spec(fn(&mut Cpu, &mut B, Inst) -> Result<(), Exit>)]
pub fn step_inst<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: Inst) -> Result<(), Exit> {
    let next = cpu.pc.wrapping_add(4);
    match inst {
        Inst::Data(inst) => data::execute(cpu, inst),
        Inst::Branch(inst) => {
            data::branch(cpu, inst);
            return Ok(());
        }
        Inst::Vector(inst) => vector::execute(cpu, inst),
        Inst::Arrange(inst) => arrange::execute(cpu, inst),
        Inst::Float(inst) => float::execute(cpu, inst),
        Inst::Memory(inst) => memory::execute(cpu, bus, inst)?,
        Inst::VectorMemory(inst) => vector_memory::execute(cpu, bus, inst)?,
        Inst::System(inst) => {
            let code = system(cpu, bus, inst)?;
            if let Some(at) = code {
                cpu.pc = next;
                return Err(Exit::InvalidateCode(at));
            }
        }
        Inst::SupervisorCall(number) => {
            // OS から戻る命令 (ERET) が排他の印を消す。
            cpu.reservation = None;
            cpu.pc = next;
            return Err(Exit::SupervisorCall(number));
        }
        Inst::Breakpoint(number) => return Err(Exit::Trap(Trap::Breakpoint(number))),
    }
    cpu.pc = next;
    Ok(())
}

/// 理由 `exit` で止まった命令のうち、完了したものの数 (0 か 1)。
///
/// # 契約
/// - 後: OS を呼ぶ命令とコードの書き換えの知らせは 1、命令の前の状態で止まる理由は 0 @flux @test(runs_stop_at_their_limits)
#[flux_rs::spec(fn(Exit) -> u64{v: v <= 1})]
#[must_use]
pub const fn completed(exit: Exit) -> u64 {
    match exit {
        Exit::SupervisorCall(_) | Exit::InvalidateCode(_) => 1,
        Exit::Budget | Exit::Gate(_) | Exit::Fault(_) | Exit::Trap(_) | Exit::Counter(_) => 0,
    }
}

/// どの状態でも同じ値を読むシステムレジスタの値。
///
/// # 契約
/// - 拒む: 状態によって違う値を読むレジスタなら `None`
/// - 後: `CTR_EL0`・`DCZID_EL0`・`CNTFRQ_EL0` の値 @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
///
/// 篩型で絞らない: レジスタごとの定数
#[flux_rs::spec(fn(SystemRegister) -> Option<u64>)]
#[must_use]
pub const fn fixed(reg: SystemRegister) -> Option<u64> {
    match reg {
        SystemRegister::CacheType => Some(CACHE_TYPE),
        SystemRegister::ZeroBlock => Some(ZERO_BLOCK),
        SystemRegister::CounterFrequency => Some(COUNTER_HZ),
        SystemRegister::Nzcv | SystemRegister::FloatControl | SystemRegister::FloatStatus | SystemRegister::Tpidr | SystemRegister::TpidrRo | SystemRegister::Counter => None,
    }
}

/// システムの命令。捨てるべきコードの行があれば、その番地を返す。
///
/// # 契約
/// - 拒む: 番地に触れられなければ `Fault`、時計を読む命令なら `Counter`
/// - 後: 命令の状態の変化 (PC は変えない)。IC IVAU なら行の番地
/// - 変える: cpu, bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
#[flux_rs::spec(fn(&mut Cpu, &mut B, System) -> Result<Option<Addr64>, Exit>)]
fn system<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: System) -> Result<Option<Addr64>, Exit> {
    match inst {
        // 参照実行器は命令を書かれた順に一つずつ終えるので、壁は何も待たない。
        System::Hint(_) | System::Barrier(_) => {}
        System::ClearExclusive => cpu.reservation = None,
        System::Read { rt, reg } => {
            let value = match reg {
                SystemRegister::Nzcv => cpu.nzcv.register(),
                SystemRegister::FloatControl => cpu.control.register(),
                SystemRegister::FloatStatus => cpu.status.register(),
                SystemRegister::Tpidr => cpu.tpidr,
                SystemRegister::TpidrRo => cpu.tpidrro,
                SystemRegister::CacheType => CACHE_TYPE,
                SystemRegister::ZeroBlock => ZERO_BLOCK,
                SystemRegister::CounterFrequency => COUNTER_HZ,
                SystemRegister::Counter => return Err(Exit::Counter(rt)),
            };
            cpu.set(rt, Size::X, value);
        }
        System::Write { rt, reg } => {
            let value = cpu.get(rt);
            match reg {
                WritableRegister::Nzcv => cpu.nzcv = Nzcv::from_register(value),
                WritableRegister::FloatControl => cpu.control = Control::from_register(value),
                WritableRegister::FloatStatus => cpu.status = Status::from_register(value),
                WritableRegister::Tpidr => cpu.tpidr = value,
            }
        }
        System::ZeroBlock(rt) => {
            // 塊は頁をまたがない。失敗した番地は、塊の先頭ではなく命令が渡した番地である (FAR_EL1)。
            let at = cpu.get(rt);
            store_data(bus, Addr64::new(line(at)), &[0; 64])
                .map_err(|fault| Exit::Fault(MemFault { addr: seen(Addr64::new(at)), ..fault }))?;
        }
        System::DataCache { op: _, rt } => touch(bus, cpu.get(rt))?,
        System::InvalidateCode(rt) => {
            let at = cpu.get(rt);
            touch(bus, at)?;
            return Ok(Some(seen(Addr64::new(line(at)))));
        }
    }
    Ok(None)
}

/// メモリの経路へ渡す番地。
///
/// # 契約
/// - 後: 札を除いた番地 ([`untagged`]) @test(tags_reach_neither_memory_nor_the_pc)
const fn seen(at: Addr64) -> Addr64 {
    Addr64::new(untagged(at.get()))
}

/// 札を除いた番地 `at` から `out` へ読む。命令がデータを読むのは全てここを通る (sake-lint の owners)。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`
/// - 後: `out` はメモリの値 @test(tags_reach_neither_memory_nor_the_pc)
/// - 変える: bus, out
/// - 失敗: 変えうる bus, out — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut B, Addr64, &mut [u8]) -> Result<(), MemFault<Addr64>>)]
fn load_data<B: Bus<Addr64>>(bus: &mut B, at: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
    bus.load(seen(at), out)
}

/// 札を除いた番地 `at` へ `data` を書く。命令がデータを書くのは全てここを通る (sake-lint の owners)。
///
/// # 契約
/// - 拒む: 書けなければ `Fault`
/// - 後: メモリは `data` の値 @test(tags_reach_neither_memory_nor_the_pc)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut B, Addr64, &[u8]) -> Result<(), MemFault<Addr64>>)]
fn store_data<B: Bus<Addr64>>(bus: &mut B, at: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
    bus.store(seen(at), data)
}

/// 番地 `at` を含む行の先頭。
///
/// # 契約
/// - 後: `at` 以下で最大の [`LINE`] の倍数
///
/// 篩型で絞らない: 番地は全てのビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(u64) -> u64)]
const fn line(at: u64) -> u64 {
    at & !(LINE - 1)
}

/// 番地 `at` を読めることを確かめる (キャッシュの操作は、読めない番地で失敗する)。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`
/// - 後: 読めた (値は捨てる)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 番地は全てのビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&mut B, u64) -> Result<(), Exit>)]
fn touch<B: Bus<Addr64>>(bus: &mut B, at: u64) -> Result<(), Exit> {
    load_data(bus, Addr64::new(at), &mut [0]).map_err(Exit::Fault)
}

/// `budget` 個の命令まで実行する。`gate` の範囲へ入ったら、その命令を実行せずに止まる。
///
/// # 契約
/// - 後: 止まった理由と、完了した命令の数 (`budget` 以下) @test(runs_stop_at_their_limits)
/// - 変える: cpu, bus
///
/// 篩型で絞らない: 実行量はどの値も受け付ける
#[flux_rs::spec(fn(&mut Cpu, &mut B, Option<Gate<Addr64>>, u64) -> Ran)]
pub fn run<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> Ran {
    let mut steps: u64 = 0;
    loop {
        let at = Addr64::new(cpu.pc);
        if gate.is_some_and(|gate| gate.contains(at)) {
            return Ran { exit: Exit::Gate(at), steps };
        }
        if steps >= budget {
            return Ran { exit: Exit::Budget, steps };
        }
        match step(cpu, bus) {
            Ok(()) => steps = steps.wrapping_add(1),
            Err(exit) => return Ran { exit, steps: steps.wrapping_add(completed(exit)) },
        }
    }
}

impl Interpreted for Cpu {
    type Exit = Exit;

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut B, u64) -> Ran)]
    fn interpret<B: Bus<Addr64>>(&mut self, bus: &mut B, budget: u64) -> Ran {
        run(self, bus, None, budget)
    }
}

impl Cpu {
    /// [`Exit::Counter`] に答えて、時計を読む命令を完了させる。
    ///
    /// # 契約
    /// - 後: `rt` が `count` で、PC が次の命令 @test(runs_stop_at_their_limits)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時計の値はどの 64 ビットもありうる
    #[flux_rs::spec(fn(&mut Self, Gpr, u64))]
    pub fn answer_counter(&mut self, rt: Gpr, count: u64) {
        self.set(rt, Size::X, count);
        self.pc = self.pc.wrapping_add(4);
    }
}

#[cfg(test)]
mod tests;
