//! libSystem が出す名前の表: システムコールをそのまま呼ぶ関数と、ホストを呼ぶ関数。

use crate::stdio::{Codec, Function, Hashing, Locking, Spawning, Unwind, Zone};

mod wrappers;

pub use wrappers::WRAPPERS;

/// `lseek` は 64 ビットの位置を返す。
pub(super) const LSEEK: (&[u8], u16) = (b"_lseek", 199);

/// ソケットと、記述子を待つ呼び出し。引数は六つまでで、四つめから先は C の呼び出しのレジスタのまま渡る。
pub(super) const SOCKETS: [(&[u8], u16); 16] = [
    (b"_recvfrom", 29),
    (b"_accept", 30),
    (b"_getpeername", 31),
    (b"_getsockname", 32),
    (b"_socket", 97),
    (b"_connect", 98),
    (b"_bind", 104),
    (b"_setsockopt", 105),
    (b"_listen", 106),
    (b"_getsockopt", 118),
    (b"_sendto", 133),
    (b"_shutdown", 134),
    (b"_select", 93),
    (b"_select$1050", 93),
    (b"_select$DARWIN_EXTSN", 93),
    (b"_poll", 230),
];

/// `send` と `recv` は、相手の番地が無い `sendto` と `recvfrom`。
pub(super) const UNADDRESSED: [(&[u8], u16); 2] = [(b"_send", 133), (b"_recv", 29)];

/// `errno` の番地を返す関数の名前。
pub(super) const ERROR: &[u8] = b"___error";

/// 自分を SIGABRT で終わらせる二つの名前。`__stack_chk_fail` は、番人の値が変わっていた関数が呼ぶ。
pub(super) const ABORTS: [&[u8]; 2] = [b"_abort", b"___stack_chk_fail"];

/// libz の関数。
pub(super) const ZLIB: [(&[u8], Function); 8] = [
    (b"_zlibVersion", Function::Codec(Codec::ZlibVersion)),
    (b"_crc32", Function::Codec(Codec::Crc32)),
    (b"_inflateInit_", Function::Codec(Codec::InflateInit)),
    (b"_inflate", Function::Codec(Codec::Inflate)),
    (b"_inflateEnd", Function::Codec(Codec::InflateEnd)),
    (b"_deflateInit_", Function::Codec(Codec::DeflateInit)),
    (b"_deflate", Function::Codec(Codec::Deflate)),
    (b"_deflateEnd", Function::Codec(Codec::DeflateEnd)),
];

/// libiconv の関数。
pub(super) const ICONV: [(&[u8], Function); 3] = [
    (b"_iconv_open", Function::Codec(Codec::IconvOpen)),
    (b"_iconv", Function::Codec(Codec::Iconv)),
    (b"_iconv_close", Function::Codec(Codec::IconvClose)),
];

/// 呼び出しの途中でゲストの関数を呼ぶ `_Unwind_*` の名前と、始めのホストの呼び出し。
pub(super) const UNWINDING: [(&[u8], Function); 4] = [
    (b"__Unwind_RaiseException", Function::Unwind(Unwind::Raise)),
    (b"__Unwind_Resume", Function::Unwind(Unwind::Resume)),
    (b"__Unwind_Backtrace", Function::Unwind(Unwind::Backtrace)),
    (b"__Unwind_DeleteException", Function::Unwind(Unwind::Delete)),
];

/// `qsort` の名前。
pub(super) const SORT: &[u8] = b"_qsort";
pub(super) const HASH_SEARCH: &[u8] = b"_hash_search";

/// 古い形の表の実行ファイルが取り込む、遅い束縛をする関数の名前。
pub(super) const BINDER: &[u8] = b"dyld_stub_binder";

/// プロセスを作るホストの関数。
pub(super) const SPAWNING: [(&[u8], Function); 13] = [
    (b"_posix_spawn_file_actions_init", Function::Spawning(Spawning::ActionsInit)),
    (b"_posix_spawn_file_actions_destroy", Function::Spawning(Spawning::ActionsDestroy)),
    (b"_posix_spawn_file_actions_adddup2", Function::Spawning(Spawning::ActionsDuplicate)),
    (b"_posix_spawnattr_init", Function::Spawning(Spawning::AttributesInit)),
    (b"_posix_spawnattr_destroy", Function::Spawning(Spawning::AttributesDestroy)),
    (b"_posix_spawnattr_setflags", Function::Spawning(Spawning::SetFlags)),
    (b"_posix_spawnattr_setpgroup", Function::Spawning(Spawning::SetGroup)),
    (b"_posix_spawnattr_setsigdefault", Function::Spawning(Spawning::SetDefaults)),
    (b"_posix_spawn", Function::Spawning(Spawning::Spawn)),
    (b"_posix_spawnp", Function::Spawning(Spawning::SpawnPath)),
    (b"_waitpid", Function::Spawning(Spawning::Wait)),
    (b"_pthread_atfork", Function::Spawning(Spawning::AtforkAdd)),
    (b"_execvp", Function::Spawning(Spawning::Execute)),
];

/// Security の暗号の乱数のホストの関数。
pub(super) const RANDOM: [(&[u8], Function); 1] = [(b"_SecRandomCopyBytes", Function::SecRandomCopyBytes)];

/// CoreFoundation の時間帯の名前を引くホストの関数。
pub(super) const TIME_ZONE: [(&[u8], Function); 6] = [
    (b"_CFTimeZoneCopySystem", Function::Zone(Zone::CopySystem)),
    (b"_CFTimeZoneGetName", Function::Zone(Zone::GetName)),
    (b"_CFStringGetLength", Function::Zone(Zone::GetLength)),
    (b"_CFStringGetCStringPtr", Function::Zone(Zone::GetCStringPointer)),
    (b"_CFStringGetBytes", Function::Zone(Zone::GetBytes)),
    (b"_CFRelease", Function::Zone(Zone::Release)),
];

/// ホストを呼ぶ関数の名前と、呼び出し。
pub(super) const HOSTED: [(&[u8], Function); 154] = [
    (b"_dispatch_semaphore_create", Function::SemaphoreCreate),
    (b"_dispatch_semaphore_signal", Function::SemaphoreSignal),
    (b"_dispatch_semaphore_wait", Function::SemaphoreWait),
    (b"_dispatch_time", Function::DispatchTime),
    (b"_dispatch_release", Function::DispatchRelease),
    (b"_clock_gettime", Function::ClockGettime),
    (b"_nanosleep", Function::Nanosleep),
    (b"_posix_memalign", Function::PosixMemalign),
    (b"_madvise", Function::Madvise),
    (b"_posix_madvise", Function::PosixMadvise),
    (b"_sigemptyset", Function::SigEmptySet),
    (b"_sigaddset", Function::SigAddSet),
    (b"_strerror_r", Function::StrerrorR),
    (b"___tolower", Function::ToLower),
    (b"___toupper", Function::ToUpper),
    (b"__NSGetExecutablePath", Function::ExecutablePath),
    (b"_pthread_attr_init", Function::ThreadAttrInit),
    (b"_pthread_attr_destroy", Function::ThreadAttrDestroy),
    (b"_pthread_attr_setstacksize", Function::ThreadAttrStackSize),
    (b"_pthread_detach", Function::ThreadDetach),
    (b"_sched_yield", Function::ThreadYield),
    (b"_opendir$INODE64", Function::Opendir),
    (b"_readdir$INODE64", Function::Readdir),
    (b"_readdir_r$INODE64", Function::ReaddirR),
    (b"_dirfd", Function::Dirfd),
    (b"_closedir", Function::Closedir),
    (b"_getcwd", Function::Getcwd),
    (b"_uname", Function::Uname),
    (b"_gethostname", Function::Gethostname),
    (b"__dyld_image_count", Function::ImageCount),
    (b"__dyld_get_image_header", Function::ImageHeader),
    (b"__dyld_get_image_name", Function::ImageName),
    (b"__dyld_get_image_vmaddr_slide", Function::ImageSlide),
    (b"_dlsym", Function::Dlsym),
    (b"__Unwind_GetGR", Function::Unwind(Unwind::GetGr)),
    (b"__Unwind_SetGR", Function::Unwind(Unwind::SetGr)),
    (b"__Unwind_GetIP", Function::Unwind(Unwind::GetIp)),
    (b"__Unwind_GetIPInfo", Function::Unwind(Unwind::GetIpInfo)),
    (b"__Unwind_SetIP", Function::Unwind(Unwind::SetIp)),
    (b"__Unwind_GetCFA", Function::Unwind(Unwind::GetCfa)),
    (b"__Unwind_GetRegionStart", Function::Unwind(Unwind::GetRegionStart)),
    (b"__Unwind_GetLanguageSpecificData", Function::Unwind(Unwind::GetLsda)),
    (b"__Unwind_GetTextRelBase", Function::Unwind(Unwind::RelativeBase)),
    (b"__Unwind_GetDataRelBase", Function::Unwind(Unwind::RelativeBase)),
    (b"_getpwuid_r", Function::GetpwuidR),
    (b"_getpwnam_r", Function::GetpwnamR),
    (b"_getgrnam_r", Function::GetgrnamR),
    (b"_signal", Function::Signal),
    (b"_pthread_sigmask", Function::ThreadMask),
    (b"_printf", Function::Printf),
    (b"_fprintf", Function::Fprintf),
    (b"_puts", Function::Puts),
    (b"_fputs", Function::Fputs),
    (b"_putchar", Function::Putchar),
    (b"_fwrite", Function::Fwrite),
    (b"_fflush", Function::Fflush),
    (b"_malloc", Function::Malloc),
    (b"_calloc", Function::Calloc),
    (b"_realloc", Function::Realloc),
    (b"_free", Function::Free),
    (b"_snprintf", Function::Snprintf),
    (b"_sprintf", Function::Sprintf),
    (b"_asprintf", Function::Asprintf),
    (b"_arc4random_uniform", Function::ArcUniform),
    (b"_hash_create", Function::Hashing(Hashing::Create)),
    (b"_strtol", Function::Strtol),
    (b"_strtoul", Function::Strtoul),
    (b"_atoi", Function::Atoi),
    (b"_atol", Function::Atol),
    (b"_strdup", Function::Strdup),
    (b"_getenv", Function::Getenv),
    (b"_fopen", Function::Fopen),
    (b"_fdopen", Function::Fdopen),
    (b"_fclose", Function::Fclose),
    (b"_fputc", Function::Fputc),
    (b"_fileno", Function::Fileno),
    (b"_fgetc", Function::Fgetc),
    (b"_fgets", Function::Fgets),
    (b"_fread", Function::Fread),
    (b"_fseek", Function::Fseek),
    (b"_ftell", Function::Ftell),
    (b"_feof", Function::Feof),
    (b"_ferror", Function::Ferror),
    (b"_atexit", Function::Atexit),
    (b"_getchar", Function::Getchar),
    (b"_ungetc", Function::Ungetc),
    (b"_getc", Function::Fgetc),
    (b"_clearerr", Function::Clearerr),
    (b"___assert_rtn", Function::Assert),
    (b"_fopen$DARWIN_EXTSN", Function::Fopen),
    (b"_fdopen$DARWIN_EXTSN", Function::Fdopen),
    (b"_pthread_key_create", Function::KeyCreate),
    (b"_pthread_setspecific", Function::SetSpecific),
    (b"_pthread_getspecific", Function::GetSpecific),
    (b"_pthread_key_delete", Function::KeyDelete),
    (b"_rand", Function::Rand),
    (b"_strerror", Function::Strerror),
    (b"_perror", Function::Perror),
    (b"_time", Function::Time),
    (b"_gettimeofday", Function::Gettimeofday),
    (b"_gmtime_r", Function::Gmtime),
    (b"_timegm", Function::Timegm),
    (b"_strftime", Function::Strftime),
    (b"_syslog", Function::Syslog),
    (b"_syslog$DARWIN_EXTSN", Function::Syslog),
    (b"_mach_absolute_time", Function::MachAbsoluteTime),
    (b"_mach_timebase_info", Function::MachTimebase),
    (b"_strptime", Function::Strptime),
    (b"__tlv_atexit", Function::TlvAtexit),
    (b"_pthread_mutexattr_init", Function::Locking(Locking::AttributesInit)),
    (b"_pthread_mutexattr_destroy", Function::Locking(Locking::AttributesDestroy)),
    (b"_pthread_mutexattr_settype", Function::Locking(Locking::AttributesSetType)),
    (b"_pthread_mutex_init", Function::Locking(Locking::MutexInit)),
    (b"_pthread_mutex_destroy", Function::Locking(Locking::MutexDestroy)),
    (b"_pthread_mutex_lock", Function::Locking(Locking::MutexLock)),
    (b"_pthread_mutex_trylock", Function::Locking(Locking::MutexTryLock)),
    (b"_pthread_mutex_unlock", Function::Locking(Locking::MutexUnlock)),
    (b"_pthread_rwlock_init", Function::Locking(Locking::RwlockInit)),
    (b"_pthread_rwlock_destroy", Function::Locking(Locking::RwlockDestroy)),
    (b"_pthread_rwlock_rdlock", Function::Locking(Locking::RwlockRead)),
    (b"_pthread_rwlock_wrlock", Function::Locking(Locking::RwlockWrite)),
    (b"_pthread_rwlock_unlock", Function::Locking(Locking::RwlockUnlock)),
    (b"_pthread_cond_init", Function::Locking(Locking::CondInit)),
    (b"_pthread_cond_signal", Function::Locking(Locking::CondSignal)),
    (b"_pthread_cond_broadcast", Function::Locking(Locking::CondBroadcast)),
    (b"_pthread_cond_timedwait", Function::Locking(Locking::CondWait)),
    (b"_pthread_cond_destroy", Function::Locking(Locking::CondDestroy)),
    (b"_sysconf", Function::Sysconf),
    (b"_getentropy", Function::Getentropy),
    (b"_pthread_self", Function::PthreadSelf),
    (b"_pthread_get_stackaddr_np", Function::StackAddress),
    (b"_pthread_get_stacksize_np", Function::StackBytes),
    (b"_pthread_setname_np", Function::SetName),
    (b"_pthread_join", Function::ThreadJoin),
    // (ゲストの地域は協定世界時なので、地方時は協定世界時)
    (b"_localtime_r", Function::Gmtime),
    (b"_dirname", Function::Dirname),
    (b"_fma", Function::Fma),
    (b"_fmod", Function::Fmod),
    (b"_remainder", Function::Remainder),
    (b"_frexp", Function::Frexp),
    (b"_ldexp", Function::Ldexp),
    (b"_scalbln", Function::Scalbln),
    (b"_scalb", Function::Scalb),
    (b"_modf", Function::Modf),
    (b"_nextafter", Function::Nextafter),
    (b"_nexttoward", Function::Nexttoward),
    (b"_fdim", Function::Fdim),
    (b"_logb", Function::Logb),
    (b"_floor", Function::Floor),
    (b"_trunc", Function::Trunc),
    (b"_setlocale", Function::Setlocale),
    (b"_pathconf", Function::Pathconf),
    (b"_vsnprintf", Function::Vsnprintf),
    (b"_realpath$DARWIN_EXTSN", Function::Realpath),
];

/// 取り込みは満たすが、呼ぶと止まる数学関数の名前。macOS の答えを 1 ビットまで作る計算を特定できていない (docs/measured/mac-libm.md)。
pub(super) const UNIDENTIFIED: [&[u8]; 35] = [
    b"___exp10",
    b"_acos",
    b"_acosh",
    b"_asin",
    b"_asinh",
    b"_atan",
    b"_atan2",
    b"_atanh",
    b"_cbrt",
    b"_cos",
    b"_cosh",
    b"_erf",
    b"_erfc",
    b"_exp",
    b"_exp2",
    b"_expm1",
    b"_hypot",
    b"_j0",
    b"_j1",
    b"_jn",
    b"_lgamma",
    b"_lgamma_r",
    b"_log",
    b"_log10",
    b"_log1p",
    b"_log2",
    b"_pow",
    b"_sin",
    b"_sinh",
    b"_tan",
    b"_tanh",
    b"_tgamma",
    b"_y0",
    b"_y1",
    b"_yn",
];
