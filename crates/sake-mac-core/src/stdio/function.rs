//! ホストの呼び出しの一覧と番号。

use sake_num::{Absent, OrAbsent as _};

use super::CLASS;

/// ホストの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// `printf`
    Printf,
    /// `fprintf`
    Fprintf,
    /// `puts`
    Puts,
    /// `fputs`
    Fputs,
    /// `putchar`
    Putchar,
    /// `fwrite`
    Fwrite,
    /// `fflush`
    Fflush,
    /// `exit` と `abort` の前の、溜めた分の書き出し (RAX の他のレジスタは変えない)。
    Flush,
    /// `__stack_chk_fail` の前の、溜めた分が無いことの確認。
    Smashed,
    /// `malloc`
    Malloc,
    /// `calloc`
    Calloc,
    /// `realloc`
    Realloc,
    /// `free`
    Free,
    /// `snprintf`
    Snprintf,
    /// `sprintf`
    Sprintf,
    /// `strtol`
    Strtol,
    /// `strtoul`
    Strtoul,
    /// `atoi`
    Atoi,
    /// `atol`
    Atol,
    /// `strdup`
    Strdup,
    /// `getenv`
    Getenv,
    /// `fopen`
    Fopen,
    /// `fdopen`
    Fdopen,
    /// `fclose`
    Fclose,
    /// `fputc`
    Fputc,
    /// `fileno`
    Fileno,
    /// `fgetc`
    Fgetc,
    /// `fgets`
    Fgets,
    /// `fread`
    Fread,
    /// `fseek`
    Fseek,
    /// `ftell`
    Ftell,
    /// `feof`
    Feof,
    /// `ferror`
    Ferror,
    /// `atexit`
    Atexit,
    /// `exit` が次に呼ぶ、`atexit` の関数 (無ければ 0)。
    NextHandler,
    /// スレッドごとの変数の番地 (`__tlv_bootstrap`)。
    TlvAddress,
    /// `sysconf`。
    Sysconf,
    /// `getentropy`。
    Getentropy,
    /// `pthread_self`。
    PthreadSelf,
    /// `pthread_get_stackaddr_np`。
    StackAddress,
    /// `pthread_get_stacksize_np`。
    StackBytes,
    /// `pthread_setname_np`。
    SetName,
    /// `pthread_mutexattr_init`。
    AttributesInit,
    /// `pthread_mutexattr_destroy`。
    AttributesDestroy,
    /// `pthread_mutexattr_settype`。
    AttributesSetType,
    /// `pthread_mutex_init`。
    MutexInit,
    /// `pthread_mutex_destroy`。
    MutexDestroy,
    /// `pthread_mutex_lock`。
    MutexLock,
    /// `pthread_mutex_trylock`。
    MutexTryLock,
    /// `pthread_mutex_unlock`。
    MutexUnlock,
    /// `dispatch_semaphore_create`
    SemaphoreCreate,
    /// `dispatch_semaphore_signal`
    SemaphoreSignal,
    /// `dispatch_semaphore_wait`
    SemaphoreWait,
    /// `dispatch_time`
    DispatchTime,
    /// `dispatch_release`
    DispatchRelease,
    /// `clock_gettime`
    ClockGettime,
    /// `nanosleep`
    Nanosleep,
    /// `posix_memalign`
    PosixMemalign,
    /// `madvise`
    Madvise,
    /// `posix_madvise`
    PosixMadvise,
    /// `sigemptyset`
    SigEmptySet,
    /// `sigaddset`
    SigAddSet,
    /// `strerror_r`
    StrerrorR,
    /// `__tolower`
    ToLower,
    /// `_NSGetExecutablePath`
    ExecutablePath,
    /// `pthread_attr_init`
    ThreadAttrInit,
    /// `pthread_attr_destroy`
    ThreadAttrDestroy,
    /// `pthread_attr_setstacksize`
    ThreadAttrStackSize,
    /// `pthread_detach`
    ThreadDetach,
    /// `opendir`
    Opendir,
    /// `readdir`
    Readdir,
    /// `readdir_r`
    ReaddirR,
    /// `dirfd`
    Dirfd,
    /// `closedir`
    Closedir,
    /// `getcwd`
    Getcwd,
    /// `uname`
    Uname,
    /// `gethostname`
    Gethostname,
    /// `_dyld_image_count`
    ImageCount,
    /// `_dyld_get_image_header`
    ImageHeader,
    /// `_dyld_get_image_name`
    ImageName,
    /// `_dyld_get_image_vmaddr_slide`
    ImageSlide,
    /// `dlsym`
    Dlsym,
    /// `_Unwind_RaiseException` の始まり。
    UnwindRaise,
    /// `_Unwind_Resume` の始まり。
    UnwindResume,
    /// `_Unwind_Backtrace` の始まり。
    UnwindBacktrace,
    /// `_Unwind_DeleteException` の始まり。
    UnwindDelete,
    /// 呼んだ personality や後始末が戻った。
    UnwindAnswered,
    /// `_Unwind_GetGR`
    UnwindGetGr,
    /// `_Unwind_SetGR`
    UnwindSetGr,
    /// `_Unwind_GetIP`
    UnwindGetIp,
    /// `_Unwind_GetIPInfo`
    UnwindGetIpInfo,
    /// `_Unwind_SetIP`
    UnwindSetIp,
    /// `_Unwind_GetCFA`
    UnwindGetCfa,
    /// `_Unwind_GetRegionStart`
    UnwindGetRegionStart,
    /// `_Unwind_GetLanguageSpecificData`
    UnwindGetLsda,
    /// `_Unwind_GetTextRelBase` と `_Unwind_GetDataRelBase`
    UnwindRelativeBase,
    /// `getpwuid_r`
    GetpwuidR,
    /// `signal`
    Signal,
    /// `pthread_sigmask`
    ThreadMask,
    /// `_tlv_atexit`。
    TlvAtexit,
    /// 今のスレッドが終わるときに次に呼ぶ、`_tlv_atexit` の関数 (無ければ 0)。
    NextTlvHandler,
    /// `qsort` の始め。
    Sort,
    /// `qsort` の比較の結果を受けて、次へ。
    Sorted,
    /// `getchar`。
    Getchar,
    /// `ungetc`。
    Ungetc,
    /// `clearerr`。
    Clearerr,
    /// `__assert_rtn`。
    Assert,
    /// `pthread_key_create`
    KeyCreate,
    /// `pthread_setspecific`
    SetSpecific,
    /// `pthread_getspecific`
    GetSpecific,
    /// `rand`
    Rand,
    /// `strerror`
    Strerror,
    /// `perror`
    Perror,
    /// `time`
    Time,
    /// `gettimeofday`
    Gettimeofday,
    /// `gmtime_r`
    Gmtime,
    /// `timegm`
    Timegm,
    /// `strftime`
    Strftime,
    /// `strptime`
    Strptime,
    /// `pthread_create`
    ThreadCreate,
    /// `pthread_join`
    ThreadJoin,
    /// スレッドの終わりに次に呼ぶ後始末の関数
    ThreadDestructor,
    /// スレッドが終わる
    ThreadOver,
    /// 他のスレッドに実行を譲る
    ThreadYield,
    /// `dirname`
    Dirname,
    /// `fma`
    Fma,
    /// `fmod`
    Fmod,
    /// `remainder`
    Remainder,
    /// `frexp`
    Frexp,
    /// `ldexp`
    Ldexp,
    /// `scalbln`
    Scalbln,
    /// `scalb`
    Scalb,
    /// `modf`
    Modf,
    /// `nextafter`
    Nextafter,
    /// `nexttoward`
    Nexttoward,
    /// `fdim`
    Fdim,
    /// `logb`
    Logb,
    /// 実機の計算を特定できていない数学関数 (呼ぶと止まる)。
    UnidentifiedMath,
    /// `setlocale`
    Setlocale,
    /// `pathconf`
    Pathconf,
    /// `vsnprintf`
    Vsnprintf,
    /// `realpath$DARWIN_EXTSN`
    Realpath,
    /// `syslog` (`$DARWIN_EXTSN` も)
    Syslog,
    /// `mach_absolute_time`
    MachAbsoluteTime,
    /// `mach_timebase_info`
    MachTimebase,
}

mod all;

impl Function {
    /// RAX に置く値。
    ///
    /// # 契約
    /// - 後: [`CLASS`] と番号 @test(numbers_and_functions_match)
    #[must_use]
    pub fn number(self) -> u32 {
        let at = (0..).zip(Function::ALL).find(|(_, function)| *function == self).map(|(at, _)| at).absent(Absent::NotFound, u32::MAX);
        CLASS | at
    }

    /// `number` の呼び出し。
    ///
    /// # 契約
    /// - 後: [`Function::number`] の逆。他の値は None @test(numbers_and_functions_match)
    #[must_use]
    pub fn from_number(number: u32) -> Option<Function> {
        // 番号は並びの位置なので、探さずに引く (libSystem の呼び出しのたびに通る)。
        let at = usize::try_from(number.checked_sub(CLASS)?).ok()?;
        Function::ALL.get(at).copied()
    }
}
