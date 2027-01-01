//! セグメントレジスタへの読み込みを、Linux の記述子の表で終える。

use sake_cpu::segment::loads_in_long_mode;
use sake_x64::{Cpu, SegmentLoad};

use super::exception::{Exception, FROM_KERNEL, recorded};
use crate::end::Signal;
use crate::machine::Stop;

/// 止まった読み込み `load` を終える。表が許さないセレクタは、誤りの符号にセレクタを持つ #GP の SIGSEGV。
///
/// # 契約
/// - 後: 読み込めれば命令を終え (TF が立っていれば SIGTRAP)、読み込めなければ状態を変えずに SIGSEGV @test(sake-linux::native x86_64_handlers_run_like_linux)
pub(super) fn finish(cpu: &mut Cpu, load: SegmentLoad, exception: &mut Exception) -> Stop {
    if !loads_in_long_mode(load.register(), load.selector()) {
        *exception = Exception { trap: 13, error: u64::from(load.selector() & 0xFFFC), code: FROM_KERNEL, at: 0, faulting: true, ..*exception };
        return Stop::Failed(Signal::SEGMENTATION);
    }
    match cpu.load_segment(load) {
        Some(trap) => {
            *exception = recorded(cpu, trap, *exception);
            Stop::Failed(Signal::TRAP)
        }
        None => Stop::Resume,
    }
}
