//! 記述子の表とシステムのレジスタを調べる命令を、Linux の値で終える。

use sake_guestmem::region::Region;
use sake_x64::Cpu;
use sake_x64::exec::SystemRequest;
use sake_x64::inst::Trap;

use super::exception::{Exception, recorded, signal};
use crate::end::{End, Signal, state};
use crate::machine::Stop;
use crate::mman::ProcessMemory;

/// 止まった命令 `request` を終える。SGDT などの書き込みは、UMIP のある CPU で Linux が肩代わりするのと同じく、書けない所が
/// あれば (読むだけのページでも) そこまでを書いて、オペランドの先頭を番地にした SEGV_MAPERR の SIGSEGV。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書き込めれば命令を終え、書けなければ SIGSEGV。記述子を調べる命令は表の答えで終える (TF が立っていれば SIGTRAP) @test(sake-linux::native x86_64_handlers_run_like_linux) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる memory — 書けなかった所より前は書かれている
pub(super) fn finish<R: Region>(cpu: &mut Cpu, memory: &mut ProcessMemory<'_, R>, request: SystemRequest, exception: &mut Exception) -> Result<Stop, End> {
    match request {
        SystemRequest::Store(store) if store.refused_by_linux() => {
            let failed = signal(Trap::Privileged, cpu.rip)?;
            *exception = recorded(cpu, Trap::Privileged, *exception);
            Ok(Stop::Failed(failed))
        }
        SystemRequest::Store(store) => {
            let value = store.what().linux_value();
            if let Some((at, len)) = store.memory() {
                let bytes = value.to_le_bytes();
                let len = usize::from(len);
                if memory.copy_out(at, bytes.get(..len).ok_or_else(|| state("システムの命令の書く長さ"))?)? < len {
                    *exception = Exception { trap: 14, error: 6, address: at, code: 1, at, faulting: true };
                    return Ok(Stop::Failed(Signal::SEGMENTATION));
                }
            }
            cpu.finish_system_store(store, value);
            Ok(Stop::Resume)
        }
        SystemRequest::Query(request) => Ok(match cpu.finish_descriptor_query(request, request.linux_answer()) {
            Some(trap) => {
                *exception = recorded(cpu, trap, *exception);
                Stop::Failed(Signal::TRAP)
            }
            None => Stop::Resume,
        }),
    }
}
