//! libSystem のホストの呼び出しの番号と、stdio の標準出力の溜め方。ゲストのメモリもファイルも知らない計算。
//!
//! libSystem の stdio と確保の関数はホストの呼び出し ([`CLASS`] の番号の `syscall`) で、中身は実行の側が持つ。
//! 溜め方は macOS の答え: パイプの標準出力の入れ物は [`BUFFER`] バイト ([`Buffer::push`])。

use core::num::NonZeroUsize;

use sake_num::{Absent, OrAbsent as _};

/// ホストの呼び出しの種類の印 (RAX の上の 8 ビット)。XNU のどの種類でもない。libSystem の頁の外の `syscall` では意味を持たない。
pub const CLASS: u32 = 0x7F00_0000;

/// パイプに書くストリーム (標準出力) が溜める長さ。
pub const BUFFER: usize = 16384;
/// ファイルに書くストリームが溜める長さ (ボリュームの `st_blksize`)。
pub const BLOCK: usize = 4096;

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
}

/// 外れた `assert` の中身。
#[derive(Clone, Copy, Debug)]
pub struct Assertion<'a> {
    /// 式。
    pub expression: &'a [u8],
    /// 関数の名前。コンパイラが渡さなければ無い。
    pub function: Option<&'a [u8]>,
    /// ファイルの名前。
    pub file: &'a [u8],
    /// 行。
    pub line: i32,
}

/// `__assert_rtn` が標準エラー出力に書く行。
///
/// # 契約
/// - 後: 関数があれば式・関数・ファイル・行を順に並べた一行、無ければファイルと行から始まる古い形の一行 @test(an_assertion_names_its_place)
#[must_use]
pub fn assertion(failed: Assertion<'_>) -> Vec<u8> {
    let Assertion { expression, function, file, line } = failed;
    match function {
        Some(function) => [&b"Assertion failed: ("[..], expression, b"), function ", function, b", file ", file, format!(", line {line}.\n").as_bytes()].concat(),
        // (macOS の答え、kikizake の組 dynamic)
        None => [file, format!(":{line}: failed assertion `").as_bytes(), expression, b"'\n"].concat(),
    }
}

impl Function {
    /// 全ての呼び出し。番号は並びの順。
    pub const ALL: [Function; 65] = [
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
        Function::ALL.into_iter().find(|function| function.number() == number)
    }
}

/// ストリームの、まだ書いていない分。溜める長さはパイプなら [`BUFFER`]、ファイルなら [`BLOCK`]。
#[derive(Debug)]
pub struct Buffer {
    held: Vec<u8>,
    size: NonZeroUsize,
}

impl Default for Buffer {
    /// パイプに書くストリームの入れ物。
    fn default() -> Buffer {
        Buffer::new(NonZeroUsize::MIN.saturating_add(BUFFER.saturating_sub(1)))
    }
}

impl Buffer {
    /// `size` バイト溜める、空の入れ物。
    #[must_use]
    pub const fn new(size: NonZeroUsize) -> Buffer {
        Buffer { held: Vec::new(), size }
    }

    /// ファイルに書くストリームの入れ物。
    #[must_use]
    pub const fn file() -> Buffer {
        Buffer::new(NonZeroUsize::MIN.saturating_add(BLOCK.saturating_sub(1)))
    }

    /// stdio の渡す一つ分 `bytes` を足し、今書く分を返す。溜めた分があって入りきらなければ、入れ物を埋めて書く。溜めた分が
    /// 無く入れ物の長さ以上なら、その倍数はそのまま書く。
    ///
    /// # 契約
    /// - 後: 返した分と残りを続けると、足した順の全て。残りは入れ物の長さ以下 @test(what_is_written_and_held_is_what_was_given)
    pub fn push(&mut self, mut bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        while !bytes.is_empty() {
            let size = self.size.get();
            let space = size.saturating_sub(self.held.len());
            let whole = bytes.len().saturating_sub(bytes.len() % self.size);
            if let Some((filling, rest)) = bytes.split_at_checked(space).filter(|(_, rest)| !self.held.is_empty() && !rest.is_empty()) {
                self.held.extend_from_slice(filling);
                out.append(&mut self.held);
                bytes = rest;
            } else if let Some((direct, rest)) = bytes.split_at_checked(whole).filter(|(direct, _)| self.held.is_empty() && !direct.is_empty()) {
                out.extend_from_slice(direct);
                bytes = rest;
            } else {
                self.held.extend_from_slice(bytes);
                bytes = &[];
            }
        }
        out
    }

    /// 溜めた分を全て取り出す。
    ///
    /// # 契約
    /// - 後: 残りは空 @test(what_is_written_and_held_is_what_was_given)
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }

    /// 溜めた長さ。
    #[must_use]
    pub const fn len(&self) -> usize {
        self.held.len()
    }

    /// 溜めた分が無い。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

#[cfg(test)]
mod tests;
