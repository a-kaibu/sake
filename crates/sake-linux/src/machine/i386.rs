//! i386: `int 0x80` の EAX の番号と、EBX・ECX・EDX・ESI・EDI・EBP の引数。答えは EAX に戻る。

use sake::end::Broken;
use sake::host::Clock;
use sake::run::Executor;
use sake_cpu::alu::low32;
use sake_cpu::exec::{Exit, cpuid};
use sake_cpu::inst::Trap;
use sake_cpu::segment::Selectors;
use sake_cpu::{Cpu, Reg};
use sake_guestmem::region::Region;
use sake_process::space::{Ran, Why};

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{Case, End, Signal, Unsupported, state};
use crate::errno::Errno;
use crate::machine::{Machine, Stop};
use crate::mman::{Failure, ProcessMemory};
use crate::segments::{RECORD, Refused, Reloaded, Segments, UserDesc};

/// システムコールの割り込みの番号 (`int 0x80`)。
const VECTOR: u8 = 0x80;
/// set_thread_area の番号。
const SET_THREAD_AREA: u32 = 243;
/// get_thread_area の番号。
const GET_THREAD_AREA: u32 = 244;
/// CPUID の番号 1 (機能の語は EDX)。
const FEATURE_LEAF: u32 = 1;
/// RDTSC の長さ。
const TIME_STAMP_LEN: u32 = 2;

/// i386 の CPU と、実行器 `X`。
#[derive(Debug)]
pub struct I386<'a, X> {
    executor: &'a mut X,
    cpu: Cpu,
    segments: Segments,
}

impl<X: Executor> I386<'_, X> {
    /// 実行器 `executor` で動かす、始める前の CPU。
    ///
    /// # 契約
    /// - 後: 記述子の無い CPU。`executor` は動かすまで変わらない @test(thread_areas_match_linux)
    /// - 変える: executor
    pub fn new(executor: &mut X) -> I386<'_, X> {
        I386 { executor, cpu: Cpu::new(0), segments: Segments::default() }
    }
}

/// CPU のアクセスの種類の、kome での種類。
///
/// # 契約
/// - 後: 同じ種類
const fn access(access: sake_cpu::exec::Access) -> kome::Access {
    match access {
        sake_cpu::exec::Access::Read => kome::Access::Read,
        sake_cpu::exec::Access::Write => kome::Access::Write,
        sake_cpu::exec::Access::Execute => kome::Access::Execute,
    }
}

/// CPU の例外の意味。
///
/// # 契約
/// - 後: システムコールの割り込みでなければ、Linux が利用者のプロセスに送るシグナル。他の割り込みは、許されない命令と同じ @test(faults_end_with_the_same_signal_as_linux)
const fn signal(trap: Trap) -> Signal {
    match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) => Signal::FloatingPoint,
        Trap::InvalidOpcode => Signal::IllegalInstruction,
        Trap::Breakpoint | Trap::SingleStep | Trap::Interrupt(3) => Signal::Trap,
        Trap::Privileged | Trap::TooLong | Trap::Overflow | Trap::Interrupt(_) | Trap::Protection => Signal::Segmentation,
    }
}

/// i386 の番地。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の状態の誤り (i386 の実行ファイルの番地は全て収まる)
/// - 後: 同じ番地
///
/// 篩型で絞らない: 番地はどの値でも (収まるかを確かめる)
#[flux_rs::spec(fn(u64) -> Result<u32, End>)]
fn narrow(at: u64) -> Result<u32, End> {
    u32::try_from(at).map_err(|_| state("32 ビットに収まらない番地"))
}

impl<X: Executor> Machine for I386<'_, X> {
    const ABI: Abi = Abi::I386;
    type Region = X::Region;

    fn begin(&mut self) -> X::Region {
        self.executor.begin()
    }

    ///
    /// 篩型で絞らない: 旗の組だけを返す
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn features(&self) -> u64 {
        let [.., features] = cpuid::leaf(FEATURE_LEAF);
        features.into()
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), End>)]
    fn start(&mut self, entry: u64, pointer: u64) -> Result<(), End> {
        let mut cpu = Cpu::new(narrow(entry)?);
        cpu.set_reg(Reg::Esp, narrow(pointer)?);
        cpu.selectors = Selectors::LINUX;
        self.cpu = cpu;
        self.segments = Segments::default();
        Ok(())
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn pc(&self) -> u64 {
        self.cpu.eip.into()
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<H>(&mut Self, &mut ProcessMemory<X::Region>, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, memory: &mut ProcessMemory<X::Region>, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let I386 { executor, cpu, segments } = self;
        let (ran, _) = memory.space.turn(left, X::blocks, |memory, budget| {
            let ran = executor.run(cpu, memory, None, budget).map_err(Broken::Executor)?;
            let why = match ran.exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Why::Trap,
            };
            Ok(Ran { exit: ran.exit, why, steps: ran.steps })
        })?;
        host.ran(ran.steps);
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::Trap(Trap::Interrupt(VECTOR)) => Stop::Call(Request {
                number: cpu.reg(Reg::Eax),
                arguments: [Reg::Ebx, Reg::Ecx, Reg::Edx, Reg::Esi, Reg::Edi, Reg::Ebp].map(|reg| cpu.reg(reg).into()),
                pointer: cpu.reg(Reg::Esp).into(),
            }),
            Exit::Fault(at) => Stop::Fault { at: at.addr.into(), access: access(at.access) },
            Exit::TimeStamp => {
                let [b0, b1, b2, b3, b4, b5, b6, b7] = host.now().nanos().to_le_bytes();
                cpu.set_reg(Reg::Eax, u32::from_le_bytes([b0, b1, b2, b3]));
                cpu.set_reg(Reg::Edx, u32::from_le_bytes([b4, b5, b6, b7]));
                cpu.eip = cpu.eip.wrapping_add(TIME_STAMP_LEN);
                Stop::Resume
            }
            Exit::LoadSegment(load) => match segments.resolve(load.register(), load.selector()) {
                Ok(base) => cpu.load_segment(load, base).map_or(Stop::Resume, |trap| Stop::Failed(signal(trap))),
                Err(Refused::Protection) => Stop::Failed(Signal::Segmentation),
                Err(Refused::Partial) => return Err(End::Unsupported(Unsupported::Segment { pc: cpu.eip.into(), selector: load.selector() })),
            },
            Exit::Trap(trap) => Stop::Failed(signal(trap)),
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).unwrap_or(&unsupported.bytes).to_vec();
                return Err(End::Unsupported(Unsupported::Instruction { pc: unsupported.eip.into(), bytes }));
            }
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        Ok((stop, ran.steps))
    }

    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &mut ProcessMemory<X::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(&mut self, memory: &mut ProcessMemory<X::Region>, request: &Request) -> Result<Option<u64>, Failure> {
        let [at, ..] = request.arguments;
        match request.number {
            SET_THREAD_AREA => set_thread_area(&mut self.cpu, &mut self.segments, memory, at).map(Some),
            GET_THREAD_AREA => get_thread_area(&self.segments, memory, at).map(Some),
            _ => Ok(None),
        }
    }

    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn answer(&mut self, value: u64) {
        self.cpu.set_reg(Reg::Eax, low32(value));
    }

    fn returned(&mut self) {
        self.cpu.selectors = self.cpu.selectors.returned();
    }
}

/// set_thread_area(2)。
///
/// # 契約
/// - 拒む: 読めない番地か、選んだ番号を書けない番地なら EFAULT。記述子が正しくないか番号が範囲の外なら EINVAL、空きが無ければ ESRCH。読み直したセグメントが番地の全てを同じに読み書きできなければ扱わない使い方
/// - 後: `at` の user_desc の記述子を書く。番号が -1 なら空きを選んで `at` へ書く @test(thread_areas_match_linux)
/// - 変える: cpu, memory, segments
/// - 失敗: 変えうる cpu, memory, segments — スタックを伸ばすか番号を書いた後で断り、記述子を書いた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
#[flux_rs::spec(fn<R>(&mut Cpu, &mut Segments, &mut ProcessMemory<R>, u64) -> Result<u64, Failure>)]
fn set_thread_area<R: Region>(cpu: &mut Cpu, segments: &mut Segments, memory: &mut ProcessMemory<R>, at: u64) -> Result<u64, Failure> {
    let mut bytes = [0; RECORD];
    if memory.copy_in(at, &mut bytes)? < RECORD {
        return Err(Errno::BadAddress.into());
    }
    let desc = UserDesc::read(&bytes);
    let entry = segments.choose(desc)?;
    if entry != desc.entry && memory.copy_out(at, &entry.to_le_bytes())? < 4 {
        return Err(Errno::BadAddress.into());
    }
    match segments.write(cpu, entry, desc)? {
        Reloaded::Whole => Ok(0),
        Reloaded::Partial => Err(Failure::Unsupported(Case::PartialSegment)),
    }
}

/// get_thread_area(2)。
///
/// # 契約
/// - 拒む: 番号を読めないか答えを書けない番地なら EFAULT、番号が範囲の外なら EINVAL
/// - 後: `at` の番号の記述子を `at` へ書く @test(thread_areas_match_linux)
/// - 変える: memory
/// - 失敗: 変えうる memory — 前の部分を書いた後で断る
///
/// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
#[flux_rs::spec(fn<R>(&Segments, &mut ProcessMemory<R>, u64) -> Result<u64, Failure>)]
fn get_thread_area<R: Region>(segments: &Segments, memory: &mut ProcessMemory<R>, at: u64) -> Result<u64, Failure> {
    let mut entry = [0; 4];
    if memory.copy_in(at, &mut entry)? < entry.len() {
        return Err(Errno::BadAddress.into());
    }
    let desc = segments.read(u32::from_le_bytes(entry))?;
    if memory.copy_out(at, &desc.bytes())? < RECORD { Err(Errno::BadAddress.into()) } else { Ok(0) }
}
