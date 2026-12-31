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

impl Function {
    /// 全ての呼び出し。番号は並びの順。
    pub const ALL: [Function; 82] = [
        Function::Printf,
        Function::Fprintf,
        Function::Puts,
        Function::Fputs,
        Function::Putchar,
        Function::Fwrite,
        Function::Fflush,
        Function::Flush,
        Function::Smashed,
        Function::Malloc,
        Function::Calloc,
        Function::Realloc,
        Function::Free,
        Function::Snprintf,
        Function::Sprintf,
        Function::Strtol,
        Function::Strtoul,
        Function::Atoi,
        Function::Atol,
        Function::Strdup,
        Function::Getenv,
        Function::Fopen,
        Function::Fdopen,
        Function::Fclose,
        Function::Fputc,
        Function::Fileno,
        Function::Fgetc,
        Function::Fgets,
        Function::Fread,
        Function::Fseek,
        Function::Ftell,
        Function::Feof,
        Function::Ferror,
        Function::Atexit,
        Function::NextHandler,
        Function::TlvAddress,
        Function::TlvAtexit,
        Function::NextTlvHandler,
        Function::Sort,
        Function::Sorted,
        Function::Getchar,
        Function::Ungetc,
        Function::Clearerr,
        Function::Assert,
        Function::KeyCreate,
        Function::SetSpecific,
        Function::GetSpecific,
        Function::Rand,
        Function::Strerror,
        Function::Perror,
        Function::Time,
        Function::Gettimeofday,
        Function::Gmtime,
        Function::Timegm,
        Function::Strftime,
        Function::Strptime,
        Function::ThreadCreate,
        Function::ThreadJoin,
        Function::ThreadDestructor,
        Function::ThreadOver,
        Function::ThreadYield,
        Function::Dirname,
        Function::Fma,
        Function::Fmod,
        Function::Remainder,
        Function::Frexp,
        Function::Ldexp,
        Function::Scalbln,
        Function::Scalb,
        Function::Modf,
        Function::Nextafter,
        Function::Nexttoward,
        Function::Fdim,
        Function::Logb,
        Function::UnidentifiedMath,
        Function::Setlocale,
        Function::Pathconf,
        Function::Vsnprintf,
        Function::Realpath,
        Function::Syslog,
        Function::MachAbsoluteTime,
        Function::MachTimebase,
    ];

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
