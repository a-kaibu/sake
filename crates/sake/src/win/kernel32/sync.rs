//! クリティカルセクション (kernel32 の `InitializeCriticalSection`・`DeleteCriticalSection`) と、ゲストの中で動く
//! 出入り (sake の kernelbase.dll、guest/crt/kernelbase.c) が待つ・起こすときに呼ぶ口 (モジュール sake の
//! `SectionWait`・`SectionWake`)。
//!
//! 所有の状態は Windows (Vista 以降) と同じくゲストの `RTL_CRITICAL_SECTION` の欄だけが持つ (LockCount・
//! RecursionCount・OwningThread、一度でもスレッドが待ったセクションは LockSemaphore も -1)。互換層が持つのは、
//! セクションごとの自動で戻る合図 (待つスレッドを起こす) だけ。抜けるスレッドは待つスレッドがあれば一つを
//! 起こし、起きたスレッドは入り直す (Windows と同じく、起こしたスレッドへ所有を渡さない)。


use crate::win::state;
use crate::end::End;
use crate::win::kernel32::Kernel32;

/// 待ったまま終わったスレッドを覚える。Windows と同じくゲストの LockCount の待つスレッドの数は減らさない
/// (guest/tls.golden の process.detach.section.lock_count)。削除はその数を待つスレッドに数えない。
#[flux_rs::spec(fn(&mut Kernel32, u32) -> Result<(), End>)]
pub(in crate::win) fn abandon(kernel32: &mut Kernel32, cs: u32) -> Result<(), End> {
    if let Some(section) = kernel32.sections.get_mut(&cs) {
        section.abandoned = section.abandoned.checked_add(1).ok_or(state("待ったまま終わったスレッドの数"))?;
    }
    Ok(())
}

