//! ユーザーモードだけで済む関数 (kernel32 のクリティカルセクションの出入り・SRW ロック・条件変数・一度だけの初期化・最後のエラー・スレッドとプロセスの
//! 番号・TLS の値・GetTickCount と、winmm の timeGetTime、user32 の PeekMessageA の「列が空」の答え)。Windows では ntdll・kernelbase・user32 が
//! システムコールなしで済ませる関数で、sake ではゲストの中で動く C の DLL (sake-crt の kernelbase.dll、
//! guest/crt/kernelbase.c) が持つ。互換層の境界を出ないので、呼び出しに翻訳したコードの出入りも互換層の処理も
//! 要らない。
//!
//! これらの名前は、import・転送・GetProcAddress のどれでも kernelbase.dll の同じ名前の export に結びつける
//! (互換層の関数の表には無い)。プロセスの初めに、実行ファイルの依存より先に kernelbase.dll を読む。
//!
//! GetTickCount と timeGetTime の値は、互換層がスレッドを実行する前にそのスレッド環境へ置く
//! ([`Windows::show_clock`])。kome の時刻は実行権の切れ目でしか進まないので、実行の間は置いた値がいつも
//! 今の時刻の値である。時計を読んで回って待つゲーム (47d8 の体験版は 6 億命令で 440 万回) が境界を出ない。

use crate::guest::Va;
use sake_kernel32_core::memory::regions::At;
use kome::ThreadId;

use crate::end::End;
use crate::pe::Symbol;

use super::api::Dll;
use super::ticks::return_words_64;
use super::env::abi::{self, Guest};
use super::ticks::{tick_count_millis, time_millis};
use super::{Env, Windows, state};

/// ゲストの中で動く関数を持つ DLL。
pub(super) const USERLAND: &str = "kernelbase.dll";

/// スレッド環境の User32Reserved の三つ目の語: 今の時刻の GetTickCount の値 (guest/crt/kernelbase.c の
/// TEB_TICK_COUNT と同じ位置)。
const TEB_TICK_COUNT: u32 = 0xB4;

/// スレッド環境の User32Reserved の四つ目の語: 今の時刻の timeGetTime の値 (guest/crt/kernelbase.c の
/// TEB_TIME_MILLIS と同じ位置)。
const TEB_TIME_MILLIS: u32 = 0xB8;

/// kernelbase.dll の同じ名前の export に結びつける関数 (DLL と名前)。
pub const IN_GUEST: [(Dll, &str); 86] = [
    (Dll::Imagehlp, "ImageLoad"),
    (Dll::Imagehlp, "ImageUnload"),
    (Dll::Kernel32, "CallNamedPipeA"),
    (Dll::Kernel32, "CallNamedPipeW"),
    (Dll::Kernel32, "EnterCriticalSection"),
    (Dll::Kernel32, "TryEnterCriticalSection"),
    (Dll::Kernel32, "LeaveCriticalSection"),
    (Dll::Kernel32, "GetLastError"),
    (Dll::Kernel32, "SetLastError"),
    (Dll::Kernel32, "GetCurrentThreadId"),
    (Dll::Kernel32, "GetCurrentProcessId"),
    (Dll::Kernel32, "IsDebuggerPresent"),
    (Dll::Kernel32, "DebugBreak"),
    (Dll::Kernel32, "FatalAppExitA"),
    (Dll::Kernel32, "FatalAppExitW"),
    (Dll::Kernel32, "TlsGetValue"),
    (Dll::Kernel32, "TlsSetValue"),
    (Dll::Kernel32, "GetTickCount"),
    (Dll::Kernel32, "InitializeSRWLock"),
    (Dll::Kernel32, "AcquireSRWLockExclusive"),
    (Dll::Kernel32, "AcquireSRWLockShared"),
    (Dll::Kernel32, "ReleaseSRWLockExclusive"),
    (Dll::Kernel32, "ReleaseSRWLockShared"),
    (Dll::Kernel32, "TryAcquireSRWLockExclusive"),
    (Dll::Kernel32, "TryAcquireSRWLockShared"),
    (Dll::Kernel32, "InitializeConditionVariable"),
    (Dll::Kernel32, "WakeConditionVariable"),
    (Dll::Kernel32, "WakeAllConditionVariable"),
    (Dll::Kernel32, "SleepConditionVariableCS"),
    (Dll::Kernel32, "SleepConditionVariableSRW"),
    (Dll::Kernel32, "InitOnceInitialize"),
    (Dll::Kernel32, "InitOnceExecuteOnce"),
    (Dll::Kernel32, "InitOnceBeginInitialize"),
    (Dll::Kernel32, "InitOnceComplete"),
    (Dll::Kernel32, "QueueUserWorkItem"),
    (Dll::Kernel32, "CreateTimerQueue"),
    (Dll::Kernel32, "CreateTimerQueueTimer"),
    (Dll::Kernel32, "ChangeTimerQueueTimer"),
    (Dll::Kernel32, "DeleteTimerQueueTimer"),
    (Dll::Kernel32, "DeleteTimerQueueEx"),
    (Dll::Kernel32, "DeleteTimerQueue"),
    (Dll::Kernel32, "RegisterWaitForSingleObject"),
    (Dll::Kernel32, "UnregisterWait"),
    (Dll::Kernel32, "UnregisterWaitEx"),
    (Dll::Kernel32, "GetOverlappedResult"),
    (Dll::Kernel32, "GetOverlappedResultEx"),
    (Dll::Winmm, "timeGetTime"),
    (Dll::User32, "PeekMessageA"),
    (Dll::Kernel32, "SubmitThreadpoolWork"),
    (Dll::Kernel32, "WaitForThreadpoolWorkCallbacks"),
    (Dll::Kernel32, "CloseThreadpoolWork"),
    (Dll::Kernel32, "TrySubmitThreadpoolCallback"),
    (Dll::Kernel32, "SetThreadpoolTimerEx"),
    (Dll::Kernel32, "SetThreadpoolTimer"),
    (Dll::Kernel32, "IsThreadpoolTimerSet"),
    (Dll::Kernel32, "WaitForThreadpoolTimerCallbacks"),
    (Dll::Kernel32, "CloseThreadpoolTimer"),
    (Dll::Kernel32, "SetThreadpoolWaitEx"),
    (Dll::Kernel32, "SetThreadpoolWait"),
    (Dll::Kernel32, "WaitForThreadpoolWaitCallbacks"),
    (Dll::Kernel32, "CloseThreadpoolWait"),
    (Dll::Kernel32, "BindIoCompletionCallback"),
    (Dll::Kernel32, "CancelThreadpoolIo"),
    (Dll::Kernel32, "CloseThreadpoolIo"),
    (Dll::Kernel32, "CreateThreadpoolIo"),
    (Dll::Kernel32, "StartThreadpoolIo"),
    (Dll::Kernel32, "WaitForThreadpoolIoCallbacks"),
    (Dll::Kernel32, "CloseThreadpool"),
    (Dll::Kernel32, "SetThreadpoolThreadMaximum"),
    (Dll::Kernel32, "SetThreadpoolThreadMinimum"),
    (Dll::Kernel32, "CloseThreadpoolCleanupGroupMembers"),
    (Dll::Kernel32, "CloseThreadpoolCleanupGroup"),
    (Dll::Kernel32, "CallbackMayRunLong"),
    (Dll::Kernel32, "DisassociateCurrentThreadFromCallback"),
    (Dll::Kernel32, "SetEventWhenCallbackReturns"),
    (Dll::Kernel32, "ReleaseMutexWhenCallbackReturns"),
    (Dll::Kernel32, "ReleaseSemaphoreWhenCallbackReturns"),
    (Dll::Kernel32, "LeaveCriticalSectionWhenCallbackReturns"),
    (Dll::Kernel32, "FreeLibraryWhenCallbackReturns"),
    (Dll::Kernel32, "CreateThreadpoolWork"),
    (Dll::Kernel32, "CreateThreadpoolTimer"),
    (Dll::Kernel32, "CreateThreadpoolWait"),
    (Dll::Kernel32, "CreateThreadpool"),
    (Dll::Kernel32, "CreateThreadpoolCleanupGroup"),
    (Dll::Kernel32, "InterlockedPushListSList"),
    (Dll::Kernel32, "InterlockedPushListSListEx"),
];

/// x64 のプログラムだけがゲストの中で呼ぶ関数。構造体の形が 32 ビットの版と違い、引数の幅を変えるだけでは呼べない。
pub(super) const IN_GUEST_WIDE: [(Dll, &str); 5] =
    [(Dll::Kernel32, "InitializeSListHead"), (Dll::Kernel32, "RtlRestoreContext"), (Dll::Kernel32, "RtlUnwind"), (Dll::Kernel32, "RtlUnwindEx"), (Dll::Kernel32, "__C_specific_handler")];

/// モジュール `module` の `symbol` が、x64 のプログラムが置く kernelbase.dll の関数か。
pub(super) fn in_guest_wide(module: &str, symbol: &Symbol) -> bool {
    in_guest(module, symbol) || listed(&IN_GUEST_WIDE, module, symbol)
}

/// モジュール `module` の `symbol` が kernelbase.dll の関数か。
///
/// # 契約
/// - 後: DLL と名前の組が IN_GUEST にあれば真 @test(every_userland_function_is_exported_by_kernelbase)
pub(super) fn in_guest(module: &str, symbol: &Symbol) -> bool {
    listed(&IN_GUEST, module, symbol)
}

/// モジュール `module` の `symbol` が表 `functions` にあるか。
fn listed(functions: &[(Dll, &str)], module: &str, symbol: &Symbol) -> bool {
    match symbol {
        Symbol::Name(name) => Dll::named(module).is_some_and(|dll| functions.iter().any(|&(owner, known)| owner == dll && known == name)),
        Symbol::Ordinal(_) => false,
    }
}

impl Windows {
    /// `module` の `symbol` がゲストの中で動く関数なら、kernelbase.dll のその export のアドレス。
    ///
    /// # 契約
    /// - 拒む: ゲストの中で動く関数でなければ `Ok(None)`。kernelbase.dll を読み込んでいないか export が無ければ `End`
    /// - 後: kernelbase.dll の同じ名前の export のアドレス @test(sake::guests critsec::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — export を引けないと分かった所で止まる
    #[flux_rs::sig(fn(&mut Self, &str, &Symbol) -> Result<Option<u32>, End>)]
    pub(super) fn guest_entry(&mut self, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
        if !in_guest(module, symbol) {
            return Ok(None);
        }
        self.export(USERLAND, symbol).map(Some)
    }

    /// これから実行するスレッド `thread` のスレッド環境に、kome の今の時刻の GetTickCount と timeGetTime の値を
    /// 置く (前に置いたのが同じスレッドの同じ時刻なら、書かない)。
    ///
    /// # 契約
    /// - 前: 動いているプロセスは `thread` のプロセス @caller
    /// - 拒む: スレッドの状態が無い、またはスレッド環境へ書けなければ `End`
    /// - 後: スレッド環境の二つの語が、kome の今の時刻の [`tick_count_millis`] の下位 32 ビットと [`time_millis`] @test(sake::guests tickcount::the_default_host_matches_windows) @test(sake::guests mmtimer::the_default_host_matches_windows) @test(sake::clockspin every_thread_reads_the_clock_of_its_own_slice)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId) -> Result<(), End>)]
    pub(crate) fn show_clock(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let shown = Some((thread, env.kernel.now()));
        if self.core.clock_shown == shown {
            return Ok(());
        }
        let now = env.kernel.now();
        let teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let (tick, _) = return_words_64(tick_count_millis(now));
        for (offset, value) in [(TEB_TICK_COUNT, tick), (TEB_TIME_MILLIS, time_millis(now))] {
            abi::write_u32(self.core.process, env, Va::new(At { base: teb.get(), offset }.address()), value).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))?;
        }
        self.core.clock_shown = shown;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{IN_GUEST, IN_GUEST_WIDE, USERLAND, in_guest, in_guest_wide};
    use crate::pe::Symbol;

    /// ゲストの中で動くどの関数も kernelbase.dll が export する (互換層の表に無いことは、葉の DLL の表も持つ
    /// sake-windows の shelf の試験が確かめる)。
    #[test]
    fn every_wide_function_is_exported_by_the_x64_kernelbase() {
        let image = crate::pe::parse_dll::<u64>(sake_crt::KERNELBASE64).unwrap();
        for (dll, name) in IN_GUEST_WIDE {
            assert!(image.exports.by_name(name).is_some(), "{name} を x64 の kernelbase.dll が export しない");
            assert!(in_guest_wide(dll.name(), &Symbol::Name(name.to_owned())));
        }
    }

    #[test]
    fn every_userland_function_is_exported_by_kernelbase() {
        let bytes = super::super::modules::runtime(USERLAND).unwrap();
        let image = crate::pe::parse_dll::<u32>(bytes).unwrap();
        for (dll, name) in IN_GUEST {
            assert!(image.exports.by_name(name).is_some(), "{name} を kernelbase.dll が export しない");
            assert!(in_guest(dll.name(), &Symbol::Name(name.to_owned())));
        }
    }
}
