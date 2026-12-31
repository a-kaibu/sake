//! libSystem が出す名前の表: システムコールをそのまま呼ぶ関数と、ホストを呼ぶ関数。

use crate::stdio::Function;

/// システムコールをそのまま呼ぶ関数の、C から見た名前と番号。
///
/// (`_exit` は C の `exit`、`__exit` は C の `_exit`。C の `exit` は `atexit` の関数を後に足した順に呼び、stdio の溜めた分を
/// 書いてから終わる)
pub const WRAPPERS: [(&[u8], u16); 32] = [
    (b"_exit", 1),
    (b"__exit", 1),
    (b"_read", 3),
    (b"_write", 4),
    (b"_open", 5),
    (b"_close", 6),
    (b"_unlink", 10),
    (b"_getpid", 20),
    (b"_getuid", 24),
    (b"_geteuid", 25),
    (b"_getppid", 39),
    (b"_dup", 41),
    (b"_getegid", 43),
    (b"_getgid", 47),
    (b"_dup2", 90),
    (b"_mkdir", 136),
    (b"_rmdir", 137),
    (b"_stat$INODE64", 338),
    (b"_fstat$INODE64", 339),
    (b"_munmap", 73),
    (b"_mprotect", 74),
    (b"_fcntl", 92),
    (b"_chdir", 12),
    (b"_chmod", 15),
    (b"_link", 9),
    (b"_rename", 128),
    (b"_access", 33),
    (b"_fsync", 95),
    (b"_readlink", 58),
    (b"_close$NOCANCEL", 399),
    (b"_pread", 153),
    (b"_pwrite", 154),
];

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

/// `qsort` の名前。
pub(super) const SORT: &[u8] = b"_qsort";

/// 古い形の表の実行ファイルが取り込む、遅い束縛をする関数の名前。
pub(super) const BINDER: &[u8] = b"dyld_stub_binder";

/// ホストを呼ぶ関数の名前と、呼び出し。
pub(super) const HOSTED: [(&[u8], Function); 81] = [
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
