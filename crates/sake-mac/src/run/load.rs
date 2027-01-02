//! 実行ファイルを置き、最初のスレッドを作る。

use kome::AddrWidth;
use sake_cpu::Flags;
use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_macho::{Refusal, Registers};
use sake_num::{Absent, OrAbsent as _};
use sake_x64::{Cpu, Reg, canonical};

use super::{Family, Options, Process, Spaces, threads};
use crate::calls::Loaded;
use crate::calls::{Pending, StandardPipe, Libc, Signals};
use crate::dynamic;
use crate::end::{End, Signal};
use crate::mman::{Layout, ProcessMemory};
use crate::stack::{self, Contents, Taken};
/// スタックの上端 (VM_USRSTACK64)。
const STACK_TOP: u64 = 0x7FF7_BFF0_0000;
/// 使えるスタックの大きさ (DFLSSIZ) と、その下の塞いだ所も含めた大きさ (MAXSSIZ)。
const STACK_SIZE: u64 = 8 << 20;
const STACK_WHOLE: u64 = 64 << 20;
/// 利用者が決められない RFLAGS (IOPL・NT・RF)。
const FLAGS_CLEAR: u32 = 0x1_7000;

/// レジスタの順 (rax rbx rcx rdx rdi rsi rbp rsp r8 から r15)。始めのレジスタと `mcontext` が同じ順で持つ。
pub(super) const ORDER: [Reg; 16] = [Reg::Rax, Reg::Rbx, Reg::Rcx, Reg::Rdx, Reg::Rdi, Reg::Rsi, Reg::Rbp, Reg::Rsp, Reg::R8, Reg::R9, Reg::R10, Reg::R11, Reg::R12, Reg::R13, Reg::R14, Reg::R15];

/// 始めるときの CPU。
///
/// # 契約
/// - 後: ファイルの決めたレジスタで、RIP は `entry`、RSP は `pointer` @test(the_registers_come_from_the_file)
fn start(registers: Registers, entry: u64, pointer: u64) -> Cpu {
    let mut cpu = Cpu::new(entry);
    for (reg, value) in ORDER.into_iter().zip(registers.general) {
        cpu.set_reg(reg, value);
    }
    cpu.set_reg(Reg::Rsp, pointer);
    let [a, b, c, d, ..] = registers.flags.to_le_bytes();
    cpu.flags = Flags::from_bits((u32::from_le_bytes([a, b, c, d]) & !FLAGS_CLEAR) | Flags::IF);
    cpu
}

/// 64 ビットの Mach-O の印。
const MAGIC: [u8; 4] = [0xCF, 0xFA, 0xED, 0xFE];

impl Process {
    /// `spaces` に実行ファイルを置き、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: macOS が始めない実行ファイル、扱わない動的リンク、大きすぎる引数、kome の失敗と資源の上限なら `End`
    /// - 後: セグメントと始めのスタックを置き、入口から始まるスレッドを持つプロセス
    /// - 失敗: 変えうる spaces, files — 途中まで置いて止まる
    #[flux_rs::spec(fn<R, S>(&mut Spaces<R>, &mut Files<S>, &[u8], Contents, Options) -> Result<Process, End>)]
    pub fn load<R: Region, S: Store>(spaces: &mut Spaces<R>, files: &mut Files<S>, exe: &[u8], contents: Contents<'_>, options: Options) -> Result<Process, End> {
    let image = sake_macho::load(exe, options.slide).map_err(|refusal| match refusal {
        Refusal::Killed(_) => End::Signaled(Signal::Kill),
        Refusal::NotExecutable | Refusal::OtherProcessor | Refusal::BadTable => End::Refused(refusal),
    })?;
    let mut linked = if image.linker { Some(dynamic::link(exe, &image)?) } else { None };
    let process = spaces.create(AddrWidth::Bits64)?;
    let mut layout = Layout::new(image.lowest);
    let whole = Taken { size: STACK_SIZE, start: STACK_TOP.saturating_sub(STACK_WHOLE) };
    let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut layout };
    memory.place(&image, whole, STACK_TOP)?;
    let (top, taken) = image.stack.map(|top| (top, None)).absent(Absent::Omitted, (STACK_TOP, Some(whole)));
    let stack = stack::initial(top, taken, contents).ok_or(End::ArgumentsTooLong)?;
    // 引数を置けないか、正準でない番地から始まるプログラムは、始まる前に終わらせられる。
    if !canonical(image.entry) || memory.copy_out(files, stack.pointer, &stack.bytes)? < stack.bytes.len() {
        return Err(End::Signaled(Signal::Kill));
    }
    let signals = linked.as_ref().map(crate::dynamic::Linked::signals).absent_with(Absent::Omitted, Signals::default);
    let mut libc = linked.as_mut().map(|linked| Libc::new(contents.path, linked.streams(), linked.input(), linked.messaging().map(|messaging| messaging.named(contents.path)), linked.thread_local())).absent_with(Absent::Omitted, Libc::default);
    let header = image.regions.iter().find(|region| region.bytes.starts_with(&MAGIC)).map(|region| region.start);
    libc.loaded = Loaded { absent: linked.as_ref().map(crate::dynamic::Linked::absent).absent_with(Absent::Omitted, Vec::new), header: header.absent(Absent::NotFound, 0), slide: image.slide, exports: linked.as_ref().map(crate::dynamic::Linked::exports).absent_with(Absent::Omitted, Vec::new), name: None, unwind: None };
    let (registers, pointer, entry) = match linked {
        Some(linked) => linked.apply(&mut memory, files, &image, &contents, stack.pointer)?,
        None => (image.registers, stack.pointer, image.entry),
    };
    let thread = memory.space.thread()?;
    Ok(Process { process, layout, thread, cpu: start(registers, entry, pointer), steps: 0, pipe: StandardPipe::default(), libc, pending: Pending::default(), signals, turns: threads::Turns::default(), pid: files.current_process().0, family: Family::default() })
    }
}
