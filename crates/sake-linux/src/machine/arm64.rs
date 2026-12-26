//! Arm64: SVC の X8 の番号と、X0 から X5 の引数。答えは X0 に戻る。SVC の中の番号は見ない。

use sake_linux_core::cpuinfo::{ARM_FEATURES, Processor};
use kome::ThreadId;
use sake_core::end::Broken;
use sake_core::host::{Clock, Work};
use sake_mem::mem::wanted;
use sake_core::exec::WideExecutor;
use sake_arm64::exec::{COUNTER_HZ, Exit, Trap};
use sake_arm64::{Cpu, Gpr, Index, Size};
use sake_cpu::alu::low32;
use sake_process::space::{Ran, Why};

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal, Unsupported, state};
use crate::machine::{Delivered, Machine, Resumed, Return, Stop};
use crate::signals::{Caught, Cause};
use crate::mman::{Failure, ProcessMemory};

/// CPU の機能の語 (AT_HWCAP): 浮動小数点 (FP)、SIMD (ASIMD)、CRC32、一命令の原子的な読み書き (ATOMICS)。
const FEATURES: u64 = 1 | 1 << 1 | 1 << 7 | 1 << 8;
/// 1 秒のナノ秒。時計の刻みも同じ細かさなので、ホストの時計の値がそのまま答えになる。
const SECOND: u64 = 1_000_000_000;
// (呼び名の無い機能を名乗ると、`cpuinfo` から落ちる)
const _: () = assert!(FEATURES >> ARM_FEATURES.len() == 0);
const _: () = assert!(COUNTER_HZ == SECOND);
/// システムレジスタを読む命令 (MRS) のうち、CPU の識別と機能のレジスタ (op0 = 3、op1 = 0、CRn = 0) を読むもの。
const IDENTIFICATION: (u32, u32) = (0xFFFF_F000, 0xD538_0000);

/// Arm64 の CPU を動かす実行器 `X`。
#[derive(Debug)]
pub struct Arm64<'a, X> {
    executor: &'a mut X,
}

impl<X: WideExecutor<Cpu, Exit = Exit>> Arm64<'_, X> {
    /// 実行器 `executor` で動かす CPU。
    ///
    /// # 契約
    /// - 後: `executor` は動かすまで変わらない @test(sake-linux::arm64 arm64::programs_end_like_linux)
    /// - 変える: executor
    pub const fn new(executor: &mut X) -> Arm64<'_, X> {
        Arm64 { executor }
    }
}

/// CPU の例外の意味。
///
/// # 契約
/// - 拒む: カーネルが代わりに答える、CPU の識別と機能のレジスタを読む命令なら `Unsupported::Instruction`
/// - 後: Linux が利用者のプロセスに送るシグナル @test(sake-linux::arm64 arm64::programs_end_like_linux)
///
/// 篩型で絞らない: 番地はどの値でも (そのまま渡すだけ)
fn signal(trap: Trap, pc: u64) -> Result<Signal, End> {
    match trap {
        Trap::Undefined(word) => {
            let (mask, wanted) = IDENTIFICATION;
            if word & mask == wanted { Err(End::Unsupported(Unsupported::Instruction { pc, bytes: word.to_le_bytes().to_vec() })) } else { Ok(Signal::ILLEGAL_INSTRUCTION) }
        }
        Trap::Breakpoint(_) => Ok(Signal::TRAP),
        Trap::PcAlignment | Trap::StackAlignment | Trap::DataAlignment(_) => Ok(Signal::BUS),
    }
}

impl<X: WideExecutor<Cpu, Exit = Exit>> Machine for Arm64<'_, X> {
    const ABI: Abi = Abi::Arm64;
    type Region = X::Region;
    type Cpu = Cpu;

    fn begin(&mut self) -> X::Region {
        self.executor.start()
    }

    ///
    /// 篩型で絞らない: 旗の組だけを返す
    fn features(&self) -> u64 {
        FEATURES
    }

    ///
    /// 篩型で絞らない: 決まった値を返すだけ
    fn processor(&self) -> Processor {
        Processor::Arm { features: FEATURES }
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(u64, u64) -> Result<Cpu, End>)]
    fn start(entry: u64, pointer: u64) -> Result<Cpu, End> {
        let mut cpu = Cpu::new(entry);
        cpu.sp = pointer;
        Ok(cpu)
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&mut Cpu, u64) -> Result<(), End>)]
    fn set_pointer(cpu: &mut Cpu, pointer: u64) -> Result<(), End> {
        cpu.sp = pointer;
        Ok(())
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    fn pc(cpu: &Cpu) -> u64 {
        cpu.pc
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<H>(&mut Self, &mut Cpu, &mut ProcessMemory<X::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, cpu: &mut Cpu, memory: &mut ProcessMemory<'_, X::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let executor = &mut *self.executor;
        let ran = memory.space.turn(thread, left, X::base, |memory, budget| {
            let (exit, steps) = executor.advance(cpu, memory, budget).map_err(Broken::Executor)?;
            let why = match exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::SupervisorCall(_) | Exit::Counter(_) | Exit::InvalidateCode(_) => Why::Trap,
            };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(Work::steps(ran.steps));
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::SupervisorCall(_) => {
                let [x0, x1, x2, x3, x4, x5, _, _, number] = cpu.first_nine();
                Stop::Call(Request { number: low32(number), arguments: [x0, x1, x2, x3, x4, x5], pointer: cpu.sp })
            }
            Exit::Fault(at) => Stop::Fault { at: at.addr.get(), access: wanted(at.access) },
            Exit::Counter(rt) => {
                cpu.answer_counter(rt, host.now().nanos());
                Stop::Resume
            }
            // どの実行器も、書き換えた命令を次に実行するときに読み直す。
            Exit::InvalidateCode(_) => Stop::Resume,
            Exit::Trap(trap) => Stop::Failed(signal(trap, cpu.pc)?),
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        Ok((stop, ran.steps))
    }

    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Cpu, &mut ProcessMemory<X::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(_: &mut Cpu, _: &mut ProcessMemory<'_, X::Region>, _: &Request) -> Result<Option<u64>, Failure> {
        Ok(None)
    }

    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(&mut Cpu, u64))]
    fn answer(cpu: &mut Cpu, value: u64) {
        cpu.set(Gpr::X(Index::RESULT), Size::X, value);
    }

    fn faulted(_: &mut Self::Cpu, _: &mut ProcessMemory<'_, Self::Region>, _: u64, _: kome::Access) -> Result<(), End> {
        Ok(())
    }

    fn deliver(_: &mut Self::Cpu, _: &mut ProcessMemory<'_, Self::Region>, _: &Caught, _: Option<Cause>) -> Result<Delivered, End> {
        Ok(Delivered::Refused)
    }

    fn returning(_: u32) -> Option<Return> {
        None
    }

    fn resumed(_: &mut Self::Cpu, _: &mut ProcessMemory<'_, Self::Region>, _: Return) -> Result<Resumed, End> {
        Err(state("Arm64 に枠から戻る呼び出しは無い"))
    }

    fn restart(cpu: &mut Self::Cpu) {
        // (`svc` は 4 バイトで、x0 と x8 はまだ引数と番号のまま)
        cpu.pc = cpu.pc.wrapping_sub(4);
    }

    fn returned(cpu: &mut Cpu) {
        // 戻る命令 (ERET) が、排他の印を消す。
        cpu.reservation = None;
    }
}
