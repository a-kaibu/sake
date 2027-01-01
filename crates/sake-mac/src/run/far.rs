//! コードセグメントをまたぐ命令。XNU の記述子の表は比べる実機が無いので持たない。表に依らず CPU が拒むのは null のセレクタ
//! (0 から 3) で、それだけは本物と同じ例外にする。Mach ヘッダ (先頭が 0xCF = IRET) から実行を始めるファイルは、積んである CS が
//! null なので、本物の macOS と同じ SIGSEGV で終わる。

use sake_cpu::segment::{CodeReach, CodeSegment, DescriptorTable};
use sake_isa::{Addr64, Bus};
use sake_x64::Cpu;
use sake_x64::exec::{Exit, FarStop};
use sake_x64::inst::Trap;

/// どのセレクタの先も移れない表。
struct NoEntries;

impl DescriptorTable for NoEntries {
    fn code(&self, _: CodeReach, _: u16) -> CodeSegment {
        CodeSegment::Refused
    }

    fn stack(&self, _: u16) -> bool {
        false
    }
}

/// 実行器が `exit` で止まった遠い命令のうち、XNU の表に依らず結果の決まるものを、その例外か読み書きの失敗にする。
///
/// # 契約
/// - 後: 遠い命令が null のセレクタへ移るか、CPU の例外か読み書きの失敗で止まるなら、その `Exit`。表を引かないと決まらない
///   遠い命令と、遠い命令でないものは `exit` のまま @test(sake-mac::macos every_file_ends_as_on_macos)
pub(super) fn settled<B: Bus<Addr64>>(cpu: &mut Cpu, memory: &mut B, exit: Exit) -> Exit {
    let Exit::Far(request) = exit else { return exit };
    match cpu.transfer_far(memory, &NoEntries, request) {
        Err(FarStop::Selector(selector)) if selector & !3 == 0 => Exit::Trap(Trap::Protection),
        Err(FarStop::Trap(trap)) => Exit::Trap(trap),
        Err(FarStop::Fault(fault)) => Exit::Fault(fault),
        Ok(_) | Err(FarStop::Selector(_) | FarStop::Compatibility(_)) => exit,
    }
}
