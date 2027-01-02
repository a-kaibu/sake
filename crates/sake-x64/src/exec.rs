//! 参照実行器: 命令を一つずつ、明示的なメモリアクセス ([`Bus`]) を通して実行する。

use sake_num::{Absent, OrAbsent as _};
use sake_cpu::Flags;
use sake_cpu::alu::Update;
use sake_isa::{Addr64, Bus, MemFault, Interpreted};

use crate::decode::{DecodeError, MAX_LEN, decode};
use crate::inst::{Count, Inst, MemRef, Op, Place, Target, Trap, Value};
use crate::state::{Core, Cpu, Reg, SegmentLoad, Vector, Width, canonical};

pub mod cpuid;
mod execute;
mod bmi;
mod far;
mod frame;
mod memory;
mod mmx;
mod narrow;
mod operand;
mod run;
mod ops;
mod sse;
mod avx;
mod system;
mod x87;

pub use crate::decoded::Decoded;
pub use far::{FarRequest, FarStop};
pub use run::{run, run_remembering};
pub use system::SystemRequest;

use memory::{Segment, address_after, address_of, linear, offset_of, reach, segment_base, segment_of, touch};

/// 実行器が扱わない命令に当たったときの記録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// 命令の番地。
    pub rip: u64,
    /// 命令の先頭から読めたバイト列。
    pub bytes: [u8; 15],
    /// `bytes` のうち読めた数。
    pub len: u8,
}

/// 実行が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// 実行量を使い切った。
    Budget,
    /// RIP が境界の範囲 ([`Gate`]) に入った。値はその番地。
    Gate(Addr64),
    /// メモリアクセスが失敗した。状態は命令の前のままである。
    Fault(MemFault<Addr64>),
    /// CPU の例外、またはソフトウェア割り込み。
    Trap(Trap),
    /// SYSCALL。命令は完了している: RCX は次の命令の番地、R11 は RFLAGS、RIP は次の命令を指す。答えを RAX に書いて
    /// 続ければ、OS が SYSRET で戻ったのと同じ状態になる。
    Syscall,
    /// この実行器が扱わない命令。ゲストの誤りではない。状態は命令の前のままである。
    Unsupported(Unsupported),
    /// RDTSC (2 バイト) に当たった。時計は実行器の外にあるので、状態は命令の前のままで、実行の統括が EDX:EAX を書いて
    /// RIP を 2 進める。
    TimeStamp,
    /// セグメントレジスタへの読み込み。記述子の表は OS が持つので、状態は命令の前のままで、実行の統括がセレクタを調べて
    /// [`Cpu::load_segment`] で終える。
    LoadSegment(SegmentLoad),
    /// システムのレジスタや記述子を調べる命令。値は OS が決めるので、状態は命令の前のままで、実行の統括が終える。
    System(SystemRequest),
    /// コードセグメントをまたいで移る命令。記述子の表は OS が持つので、状態は命令の前のままで、実行の統括が
    /// [`Cpu::transfer_far`] で終える。
    Far(FarRequest),
}

/// [`run`] の結果。
pub type Ran = sake_isa::Ran<Exit>;

/// 完了した一つの命令についての情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// この命令が書いたフラグのうち、仕様が値を定めていないビット。
    pub undefined: u32,
}

/// 一つの命令がメモリへ行う、ただ一度の書き込み。
#[derive(Clone, Copy, Debug)]
struct Store {
    addr: Addr64,
    /// 小さい順の値。
    bytes: [u8; 32],
    /// 書くバイト数。
    len: usize,
}

/// 命令の後に起こすトラップと、書き込み。
#[derive(Clone, Copy, Debug)]
struct Done {
    store: Option<Store>,
    after: Option<Exit>,
}

impl Done {
    const NOTHING: Done = Done { store: None, after: None };

    /// 書き込み `store` だけをして、後のトラップの無い完了。
    const fn store(store: Option<Store>) -> Done {
        Done { store, after: None }
    }

    /// 書き込み無しで命令を完了してから `exit` で止まる完了。
    const fn after(exit: Exit) -> Done {
        Done { store: None, after: Some(exit) }
    }
}

/// 一つの命令の実行の文脈。`old` は命令の前の状態、`next` と `vector` は命令の後の状態になる写し。
struct Ctx<'a, B> {
    old: &'a Cpu,
    next: Core,
    vector: &'a mut Written,
    bus: &'a mut B,
    undefined: u32,
    /// 命令がメモリのオペランドを読んで書き戻すか ([`Op::writes_back_memory`])。
    updates: bool,
}

/// 命令がベクトルか x87 の状態に触れたときだけ持つ、その写し。
#[derive(Default)]
struct Written(Option<Vector>);

impl Written {
    /// 書くための写し。初めて呼ぶと命令の前の状態 `old` から作る。
    fn of(&mut self, old: &Cpu) -> &mut Vector {
        self.0.get_or_insert_with(|| old.vector())
    }
}

/// RIP の命令を、読める範囲で読む。読めた数と、途中で止まったならその理由を返す。
#[flux_rs::spec(fn(&mut B, u64) -> ([u8; 15], u8, Option<Exit>))]
fn fetch<B: Bus<Addr64>>(bus: &mut B, rip: u64) -> ([u8; 15], u8, Option<Exit>) {
    let mut bytes = [0; 15];
    if let Ok(addr) = reach(rip, MAX_LEN, Segment::Data)
        && bus.fetch(addr, &mut bytes) == Ok(())
    {
        return (bytes, MAX_LEN, None);
    }
    // 命令が読める範囲の終わり近くにある。一バイトずつ、読めるところまで読む。
    let mut len = 0u8;
    for byte in &mut bytes {
        let read = match reach(rip.wrapping_add(u64::from(len)), 1, Segment::Data) {
            Ok(addr) => bus.fetch(addr, core::slice::from_mut(byte)).map_err(Exit::Fault),
            Err(exit) => Err(exit),
        };
        if let Err(exit) = read {
            return (bytes, len, Some(exit));
        }
        len = len.wrapping_add(1);
    }
    (bytes, len, None)
}

/// `rip` の命令を読んで解読する。読めない・解読できないなら、その命令を実行したときの止まる理由 (状態は変えない) を返す。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`、15 バイトを超えれば `Trap(TooLong)`、扱わない命令は `Unsupported`、定義されていない命令は `Trap(InvalidOpcode)`
/// - 後: `rip` の命令の解読 @test(sake-x64::exec contract::unsupported_and_undefined_instructions_are_different) @test(sake-x64::exec contract::an_instruction_longer_than_fifteen_bytes_is_refused)
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない) @test(sake-x64::exec contract::fetching_past_the_end_of_memory_faults_as_execute)
#[flux_rs::spec(fn(&mut B, u64) -> Result<Inst, Exit>)]
pub fn fetch_decode<B: Bus<Addr64>>(bus: &mut B, rip: u64) -> Result<Inst, Exit> {
    fetch_with(bus, rip, |bytes, len| decode(bytes.get(..usize::from(len)).absent(Absent::PastEnd, bytes), rip))
}

/// [`fetch_decode`] を、読めたバイトの解読の仕方 `decode` を差し替えて行う。
fn fetch_with<B: Bus<Addr64>>(bus: &mut B, rip: u64, decode: impl FnOnce(&[u8; 15], u8) -> Result<Inst, DecodeError>) -> Result<Inst, Exit> {
    let (bytes, len, stopped) = fetch(bus, rip);
    match decode(&bytes, len) {
        Ok(inst) => Ok(inst),
        // 15 バイト読めていれば `Short` にはならない。読めなかった理由が必ずある。
        Err(DecodeError::Short) => Err(stopped.absent(Absent::NotFound, Exit::Trap(Trap::TooLong))),
        Err(DecodeError::Unsupported) => Err(Exit::Unsupported(Unsupported { rip, bytes, len })),
        Err(DecodeError::Invalid) => Err(Exit::Trap(Trap::InvalidOpcode)),
        Err(DecodeError::TooLong) => Err(Exit::Trap(Trap::TooLong)),
    }
}

/// 命令を一つ実行する。
///
/// # 契約
/// - 拒む: 止まる理由 (fault、扱わない命令、CPU の例外、ソフトウェア割り込み、SYSCALL、一命令ごとのトラップ)
/// - 後: 命令を一つ (文字列命令では一回の繰り返し) 実行し、書き込みは他の全ての読み出しの後に一度だけ行い (ENTER は CPU と同じく一語ずつ積みながら読む)、未定義にしたフラグのビットを返す @test(random_instructions_match_the_cpu) @test(sake-x64::exec contract::a_rep_instruction_runs_one_element_per_step)
/// - 失敗: 変えうる cpu, bus — [`completed`] が 1 の理由 (INT3・INT n・SYSCALL・一命令ごとのトラップ) では命令は完了して状態とメモリを書く。CALL の分岐先が正準でないときは戻る番地だけを、#XM では MXCSR のフラグを、MMX の命令は x87 から MMX の状態への移りを書く。ENTER は途中の例外の前に積んだ語をメモリに残す。他では何も変えない @test(sake-x64::exec contract::a_refused_instruction_changes_nothing)
pub fn step<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B) -> Result<Stepped, Exit> {
    let inst = fetch_decode(bus, cpu.rip)?;
    step_inst(cpu, bus, inst)
}

/// 解読した命令 `inst` を今の RIP の命令として一つ実行する ([`step`] と同じ意味。命令のバイトは読まない)。
///
/// # 契約
/// - 拒む: [`step`] と同じ (読めない・解読できない命令を除く)
/// - 後: [`step`] と同じ。次の RIP は今の RIP に `inst.len` を足した値 @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cpu, bus — [`step`] と同じ @test(sake-x64::exec contract::a_refused_instruction_changes_nothing)
pub fn step_inst<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: Inst) -> Result<Stepped, Exit> {
    let single_step = cpu.flags.any(Flags::TF);
    let mut next = cpu.core();
    next.rip = cpu.rip.wrapping_add(u64::from(inst.len));
    // 写しは文脈の外に置き、書かない命令では中身を移さない。
    let mut written = Written::default();
    let mut ctx = Ctx { old: cpu, next, vector: &mut written, bus, undefined: 0, updates: inst.op.writes_back_memory() };
    let done = ctx.execute(inst.op);
    let (next, undefined) = (ctx.next, ctx.undefined);
    let vector = written.0.as_ref();
    if done.is_err()
        && let Some(vector) = vector
    {
        // 命令が止まっても残るのは、MXCSR のフラグと、x87 から MMX の状態への移りだけ。
        (cpu.mxcsr, cpu.fpu) = (vector.mxcsr, vector.fpu);
    }
    let done = done.map_err(|exit| reported(inst.op, exit))?;
    if let Some(store) = done.store {
        store.write(bus)?;
    }
    if let Some(exit) = done.after {
        // 完了しない理由 (積んだ後の CALL の分岐の例外) では、レジスタは命令の前のまま。
        if completed(exit) != 0 {
            commit(cpu, &next, vector);
        }
        return Err(exit);
    }
    commit(cpu, &next, vector);
    if single_step {
        return Err(Exit::Trap(Trap::SingleStep));
    }
    Ok(Stepped { undefined })
}

/// 命令が書いた写しを状態にする。
const fn commit(cpu: &mut Cpu, next: &Core, vector: Option<&Vector>) {
    cpu.adopt_core(next);
    if let Some(vector) = vector {
        cpu.adopt_vector(vector);
    }
}

/// メモリアクセスの失敗なら命令 `op` が報せる形 ([`Op::reported`])、他はそのまま。
fn reported(op: Op, exit: Exit) -> Exit {
    match exit {
        Exit::Fault(fault) => Exit::Fault(op.reported(fault)),
        Exit::Budget | Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) | Exit::System(_) | Exit::Far(_) => exit,
    }
}

/// [`step`] が `exit` で止まったとき、その命令を完了した数に数えるか。
///
/// # 契約
/// - 後: 命令を完了してから止まったなら 1、命令の前の状態のまま止まったなら 0 @flux @test(sake-x64::exec contract::a_refused_instruction_changes_nothing)
#[must_use]
#[flux_rs::spec(fn(Exit) -> u64{v: v <= 1})]
pub const fn completed(exit: Exit) -> u64 {
    match exit {
        Exit::Syscall | Exit::Trap(Trap::Breakpoint | Trap::Interrupt(_) | Trap::SingleStep | Trap::Int1) => 1,
        Exit::Trap(Trap::DivideError(_) | Trap::InvalidOpcode | Trap::Privileged | Trap::TooLong | Trap::Protection | Trap::Stack | Trap::SimdError(_) | Trap::FloatError(_))
        | Exit::Budget
        | Exit::Gate(_)
        | Exit::Fault(_)
        | Exit::Unsupported(_)
        | Exit::TimeStamp
        | Exit::LoadSegment(_)
        | Exit::System(_)
        | Exit::Far(_) => 0,
    }
}

impl Interpreted for Cpu {
    type Exit = Exit;

    #[flux_rs::spec(fn(&mut Self, &mut B, u64) -> Ran)]
    fn interpret<B: Bus<Addr64>>(&mut self, bus: &mut B, budget: u64) -> Ran {
        run(self, bus, None, budget)
    }
}
