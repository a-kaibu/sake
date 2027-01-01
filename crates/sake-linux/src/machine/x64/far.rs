//! コードセグメントをまたぐ命令を、Linux の記述子の表で終える。

use sake_cpu::segment::LinuxTable;
use sake_isa::{Addr64, Bus};
use sake_x64::Cpu;
use sake_x64::exec::{Exit, FarStop};
use sake_x64::inst::Trap;

use super::exception::{Exception, FROM_KERNEL, recorded, signal};
use crate::end::{End, Signal, Unsupported};
use crate::machine::Stop;

/// 表を調べ終えた遠い命令の結果。
pub(super) type Outcome = Option<Result<Option<Trap>, FarStop>>;

/// 実行器が `exit` で止まった遠い命令を、ページを扱える間に終える。読み書きの失敗は、他の命令と同じ失敗にして返す。
///
/// # 契約
/// - 後: 遠い命令でなければ `exit` のまま。遠い命令の読み書きの失敗は `Exit::Fault` @test(sake-linux::native x86_64_handlers_run_like_linux)
/// - 失敗: 変えうる cpu, memory — [`Cpu::transfer_far`] と同じ
pub(super) fn settle<B: Bus<Addr64>>(cpu: &mut Cpu, memory: &mut B, exit: Exit) -> (Exit, Outcome) {
    let Exit::Far(request) = exit else { return (exit, None) };
    match cpu.transfer_far(memory, &LinuxTable, request) {
        Err(FarStop::Fault(at)) => (Exit::Fault(at), None),
        outcome => (exit, Some(outcome)),
    }
}

/// 終えた遠い命令の結果をプロセスの止まり方にする。表が許さないセレクタは、誤りの符号にセレクタを持つ #GP の SIGSEGV。
///
/// # 契約
/// - 拒む: 32 ビットのコードへ移る命令なら `End`
/// - 後: 移れれば続ける (TF が立っていれば SIGTRAP)。移れなければその例外のシグナル @test(sake-linux::native x86_64_handlers_run_like_linux)
pub(super) fn finish(cpu: &Cpu, outcome: Outcome, exception: &mut Exception) -> Result<Stop, End> {
    let trap = match outcome {
        None | Some(Ok(None)) => return Ok(Stop::Resume),
        Some(Ok(Some(trap)) | Err(FarStop::Trap(trap))) => trap,
        Some(Err(FarStop::Selector(selector))) => {
            *exception = Exception { trap: 13, error: u64::from(selector & 0xFFFC), code: FROM_KERNEL, at: 0, faulting: true, ..*exception };
            return Ok(Stop::Failed(Signal::SEGMENTATION));
        }
        Some(Err(FarStop::Compatibility(selector))) => return Err(End::Unsupported(Unsupported::Compatibility { pc: cpu.rip, selector })),
        // (読み書きの失敗は `settle` が `Exit::Fault` にしている)
        Some(Err(FarStop::Fault(at))) => return Ok(Stop::Fault { at: at.addr.get(), access: sake_mem::mem::wanted(at.access) }),
    };
    let failed = signal(trap, cpu.rip)?;
    *exception = recorded(cpu, trap, *exception);
    Ok(Stop::Failed(failed))
}
