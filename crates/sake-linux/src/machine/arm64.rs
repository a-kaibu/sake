//! Arm64: SVC の X8 の番号と、X0 から X5 の引数。答えは X0 に戻る。SVC の中の番号は見ない。

use sake::host::Clock;
use sake_arm64::exec::{self, COUNTER_HZ, Exit, Trap};
use sake_arm64::{Cpu, Gpr, Index, Size};
use sake_cpu::alu::low32;
use sake_guestmem::region::VecRegion;
use sake_isa::Access;
use sake_process::space::{Ran, Why};

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal, Unsupported, state};
use crate::machine::{Machine, Stop};
use crate::mman::{Failure, ProcessMemory};

/// CPU の機能の語 (AT_HWCAP): 浮動小数点 (FP)、SIMD (ASIMD)、CRC32、一命令の原子的な読み書き (ATOMICS)。
const FEATURES: u64 = 1 | 1 << 1 | 1 << 7 | 1 << 8;
/// 1 秒のナノ秒。時計の刻みも同じ細かさなので、ホストの時計の値がそのまま答えになる。
const SECOND: u64 = 1_000_000_000;
const _: () = assert!(COUNTER_HZ == SECOND);
/// システムレジスタを読む命令 (MRS) のうち、CPU の識別と機能のレジスタ (op0 = 3、op1 = 0、CRn = 0) を読むもの。
const IDENTIFICATION: (u32, u32) = (0xFFFF_F000, 0xD538_0000);

/// Arm64 の CPU と、参照実行器。
#[derive(Clone, Debug)]
pub struct Arm64 {
    cpu: Cpu,
}

impl Default for Arm64 {
    /// 始める前の CPU。
    fn default() -> Arm64 {
        Arm64 { cpu: Cpu::new(0) }
    }
}

/// CPU の例外の意味。
///
/// # 契約
/// - 拒む: カーネルが代わりに答える、CPU の識別と機能のレジスタを読む命令なら `Unsupported::Instruction`
/// - 後: Linux が利用者のプロセスに送るシグナル @test(sake-linux::arm64 arm64::programs_end_like_linux)
///
/// 篩型で絞らない: 番地はどの値でも (そのまま渡すだけ)
#[flux_rs::spec(fn(Trap, u64) -> Result<Signal, End>)]
fn signal(trap: Trap, pc: u64) -> Result<Signal, End> {
    match trap {
        Trap::Undefined(word) => {
            let (mask, wanted) = IDENTIFICATION;
            if word & mask == wanted { Err(End::Unsupported(Unsupported::Instruction { pc, bytes: word.to_le_bytes().to_vec() })) } else { Ok(Signal::IllegalInstruction) }
        }
        Trap::Breakpoint(_) => Ok(Signal::Trap),
        Trap::PcAlignment | Trap::StackAlignment | Trap::DataAlignment(_) => Ok(Signal::Bus),
    }
}

/// CPU のアクセスの種類の、kome での種類。
///
/// # 契約
/// - 後: 同じ種類
const fn access(access: Access) -> kome::Access {
    match access {
        Access::Read => kome::Access::Read,
        Access::Write => kome::Access::Write,
        Access::Execute => kome::Access::Execute,
    }
}

impl Machine for Arm64 {
    const ABI: Abi = Abi::Arm64;
    type Region = VecRegion;

    fn begin(&mut self) -> VecRegion {
        VecRegion::default()
    }

    ///
    /// 篩型で絞らない: 旗の組だけを返す
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn features(&self) -> u64 {
        FEATURES
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), End>)]
    fn start(&mut self, entry: u64, pointer: u64) -> Result<(), End> {
        self.cpu = Cpu::new(entry);
        self.cpu.sp = pointer;
        Ok(())
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn pc(&self) -> u64 {
        self.cpu.pc
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<H>(&mut Self, &mut ProcessMemory<VecRegion>, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, memory: &mut ProcessMemory<VecRegion>, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let cpu = &mut self.cpu;
        let (ran, _) = memory.space.turn(left, |_| None, |memory, budget| {
            let ran = exec::run(cpu, memory, None, budget);
            let why = match ran.exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::SupervisorCall(_) | Exit::Counter(_) | Exit::InvalidateCode(_) => Why::Trap,
            };
            Ok(Ran { exit: ran.exit, why, steps: ran.steps })
        })?;
        host.ran(ran.steps);
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::SupervisorCall(_) => {
                let [x0, x1, x2, x3, x4, x5, _, _, number] = cpu.first_nine();
                Stop::Call(Request { number: low32(number), arguments: [x0, x1, x2, x3, x4, x5], pointer: cpu.sp })
            }
            Exit::Fault(at) => Stop::Fault { at: at.addr.get(), access: access(at.access) },
            Exit::Counter(rt) => {
                cpu.answer_counter(rt, host.now().nanos());
                Stop::Resume
            }
            // 参照実行器は、命令を実行するたびに読み直す。
            Exit::InvalidateCode(_) => Stop::Resume,
            Exit::Trap(trap) => Stop::Failed(signal(trap, cpu.pc)?),
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        Ok((stop, ran.steps))
    }

    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &mut ProcessMemory<VecRegion>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(&mut self, _: &mut ProcessMemory<VecRegion>, _: &Request) -> Result<Option<u64>, Failure> {
        Ok(None)
    }

    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn answer(&mut self, value: u64) {
        self.cpu.set(Gpr::X(Index::RESULT), Size::X, value);
    }

    fn returned(&mut self) {
        // 戻る命令 (ERET) が、排他の印を消す。
        self.cpu.reservation = None;
    }
}
