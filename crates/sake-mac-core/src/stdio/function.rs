//! ホストの呼び出しの一覧と番号。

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
    /// libz と libiconv の呼び出し。
    Codec(Codec),
    /// mutex と rwlock の呼び出し。
    Locking(Locking),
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
    /// `__toupper`
    ToUpper,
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
    /// `_Unwind_*` の一つ。
    Unwind(Unwind),
    /// プロセスを作る呼び出しの一つ。
    Spawning(Spawning),
    /// CoreFoundation の時間帯の一つ。
    Zone(Zone),
    /// `getpwuid_r`
    GetpwuidR,
    /// `getpwnam_r`
    GetpwnamR,
    /// `getgrnam_r`
    GetgrnamR,
    /// `SecRandomCopyBytes`
    SecRandomCopyBytes,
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
    /// `pthread_key_delete`
    KeyDelete,
    /// `hash_create`・`hash_search` の一つ。
    Hashing(Hashing),
    /// `asprintf`
    Asprintf,
    /// `arc4random_uniform`
    ArcUniform,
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
    /// `floor`
    Floor,
    /// `trunc`
    Trunc,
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
mod codec;
mod locking;
mod spawning;
mod unwind;
mod zone;
mod numbered;
pub use codec::Codec;
pub use spawning::Spawning;
pub use unwind::Unwind;
pub use locking::Locking;
pub use zone::Zone;

/// libSystem の文字列の表の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hashing {
    /// `hash_create`
    Create,
    /// `hash_search` の探しと追加。置き換えの関数を呼ぶなら、その番地を返す。
    Find,
    /// `hash_search` の、置き換えの関数の後の書き込み。
    Store,
}
