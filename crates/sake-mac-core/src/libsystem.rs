//! 自前の libSystem: システムコールを呼ぶ関数と文字列の関数と、ホストを呼ぶ stdio と確保の関数の機械語と、その使うデータ。
//!
//! 一枚のコードの頁と、その次の一枚のデータの頁 (`errno`、スタックの番人の値、`stdout` と `stderr`) に置く。コードは番地を命令の位置
//! からの距離で指し、データの中の番地は置く番地 (`library` の引数) で決まる。
//!
//! macOS のシステムコールは、失敗なら桁上げの旗を立てて RAX に errno を返す。C の関数は errno へ書いて -1 を返す。

use crate::ctype;
use sake_num::{Absent, OrAbsent as _};

use crate::stdio::Function;
use crate::strings;

mod code;
mod symbols;
mod threads;

use code::{fork, CHKSTK, abort, address, begin, checked, exit, host, isatty, jump, map, maskrune, pipe, raise, sort, hash_search, trampoline, to_errno, unwinding, wrapper};
use crate::bind::{LIBICONV, LIBZ, SECURITY};
use crate::foundation::library::COREFOUNDATION;
use symbols::{ABORTS, BINDER, ERROR, HOSTED, LSEEK, SOCKETS, SORT, HASH_SEARCH, SPAWNING, TIME_ZONE, RANDOM, ZLIB, ICONV, UNADDRESSED, UNIDENTIFIED, UNWINDING};
pub use symbols::WRAPPERS;

/// コードを置く場所の大きさ。データの頁は、コードの始まりからこれだけ後ろ。
pub const PAGE: usize = 0x4000;

/// システムコールの種類 (BSD) の印。
const BSD: u32 = 0x200_0000;

/// 番人の値の名前と、データの頁の中の位置。
const GUARD: (&[u8], usize) = (b"___stack_chk_guard", 8);
/// 番人の値。macOS は実行のたびに乱数で決めるので、値を当てにするプログラムは無い。下のバイトは 0 (文字列の書き込みが越えられない)。
const GUARD_VALUE: u64 = 0x5A3C_96F1_D2B4_7800;

/// `FILE *` の変数の名前と、指す記述子。
pub const STREAMS: [(&[u8], u8); 2] = [(b"___stdoutp", 1), (b"___stderrp", 2)];
/// データの頁の中の、`FILE *` の変数の位置と、指す先の `FILE` の位置と大きさ。
const POINTERS: usize = 16;
const FILES: usize = 48;
const FILE: usize = 64;
/// `FILE` の中の記述子の番号 (`_file`) の位置。`fileno` の書き方によっては、ここを直に読む。
const DESCRIPTOR: usize = 18;
/// 環境の並び (`envp`) の番地を置く位置。実行の側が始める前に書く。
pub const ENVIRONMENT: usize = FILES + FILE * (STREAMS.len() + 1);
/// `argv` と `argc` を置く位置 (`_NSGetArgv`・`_NSGetArgc` が番地を返す)。
pub const ARGUMENTS: usize = ENVIRONMENT + 8;
/// `argc` を置く位置。
pub const COUNT: usize = ARGUMENTS + 8;
/// `_DefaultRuneLocale` を置く位置。
const RUNES: usize = COUNT + 8;
/// 標準入力の `FILE *` の変数の名前と、位置と、指す `FILE` の位置。
const INPUT: (&[u8], usize, usize) = (b"___stdinp", POINTERS + 8 * STREAMS.len(), FILES + FILE * STREAMS.len());

/// コードの頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    /// コードの頁の先頭からのバイト列。
    pub code: Vec<u8>,
    /// データの頁の初めの中身 (後ろは 0)。
    pub data: Vec<u8>,
    /// 名前と、コードの先頭からの位置 (データの名前は [`PAGE`] より後ろ)。
    pub symbols: Vec<(&'static [u8], usize)>,
    /// `FILE *` の値と、その記述子。
    pub streams: [(u64, u8); 2],
    /// 標準入力の `FILE *` の値 (記述子は 0)。
    pub input: u64,
    /// `main` が戻る先の位置: 戻り値で `exit` する。
    pub main_return: usize,
}

impl Library {
    /// `name` の関数の位置。
    ///
    /// # 契約
    /// - 後: この libSystem にある名前なら、コードの先頭からの位置 @test(every_function_makes_its_call)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<usize> {
        self.symbols.iter().find(|(known, _)| *known == name).map(|(_, at)| *at)
    }

    /// 自前のフレームワークに無い名前のうち、ライブラリ `from` のもので、ここに置いた関数の位置。
    ///
    /// # 契約
    /// - 後: CoreFoundation は時間帯の名前を引く関数、Security は暗号の乱数、libz と libiconv はそれぞれの関数だけを引ける
    ///   @test(frameworks_give_only_their_own_functions)
    #[must_use]
    pub fn framework(&self, from: &[u8], name: &[u8]) -> Option<usize> {
        let table: &[(&[u8], Function)] = if from == COREFOUNDATION {
            &TIME_ZONE
        } else if from == SECURITY {
            &RANDOM
        } else if from == LIBZ {
            &ZLIB
        } else if from == LIBICONV {
            &ICONV
        } else {
            &[]
        };
        table.iter().any(|(known, _)| *known == name).then(|| self.find(name)).flatten()
    }
}

/// ハンドラから戻る所の名前 (ゲストには見せない)。
pub const TRAMPOLINE: &[u8] = b"__sigtramp";
/// libdispatch がプロセスを止めるときに実行する命令 (`ud2`) の名前 (ゲストには見せない)。
pub const CRASH: &[u8] = b"__dispatch_crash";

/// libSystem を作る。
///
/// # 契約
/// - 後: [`WRAPPERS`] と `_lseek`・`___error`・`_abort`・`___stack_chk_fail` とホストを呼ぶ関数と `main` の戻り先を持つ一枚の頁に収まるコードと、番人の値を持つデータ @test(every_function_makes_its_call)
#[must_use]
#[flux_rs::spec(fn(u64) -> Library)]
pub fn library(base: u64) -> Library {
    let mut code = Vec::new();
    let mut symbols = Vec::new();
    for (name, number) in WRAPPERS.into_iter().chain([LSEEK]) {
        symbols.push((name, begin(&mut code)));
        if name == b"_exit" {
            exit(&mut code);
        }
        wrapper(&mut code, number);
    }
    for (name, number) in SOCKETS {
        symbols.push((name, begin(&mut code)));
        wrapper(&mut code, number);
    }
    for (name, number) in UNADDRESSED {
        symbols.push((name, begin(&mut code)));
        // xor r8d, r8d ; xor r9d, r9d
        code.extend_from_slice(&[0x45, 0x31, 0xC0, 0x45, 0x31, 0xC9]);
        wrapper(&mut code, number);
    }
    // ___error: lea rax, [rip+errno] ; ret
    symbols.push((ERROR, begin(&mut code)));
    code.extend_from_slice(&[0x48, 0x8D, 0x05]);
    let after = code.len().saturating_add(4);
    code.extend_from_slice(&to_errno(after));
    code.push(0xC3);
    // (`abort` は溜めた分を書いてから終わる。`__stack_chk_fail` で溜めた分がある形は確かめていない)
    let [first, second] = ABORTS;
    let at = begin(&mut code);
    host(&mut code, Function::Flush);
    abort(&mut code);
    symbols.push((first, at));
    symbols.push((second, begin(&mut code)));
    host(&mut code, Function::Smashed);
    abort(&mut code);
    symbols.push((b"_isatty", begin(&mut code)));
    isatty(&mut code);
    symbols.push((b"_raise", begin(&mut code)));
    raise(&mut code);
    for (name, bytes) in strings::FUNCTIONS.into_iter().chain([CHKSTK, (b"____chkstk_darwin", CHKSTK.1)]) {
        symbols.push((name, begin(&mut code)));
        code.extend_from_slice(bytes);
    }
    let aborting = at;
    for (name, plain) in strings::CHECKED {
        let target = symbols.iter().find(|(known, _)| *known == plain).map(|(_, at)| *at).absent(Absent::NotFound, aborting);
        symbols.push((name, begin(&mut code)));
        checked(&mut code, target, aborting);
    }
    symbols.push((b"_fork", begin(&mut code)));
    fork(&mut code);
    symbols.push((b"___maskrune", begin(&mut code)));
    maskrune(&mut code);
    for (name, function) in HOSTED.into_iter().chain(SPAWNING).chain(TIME_ZONE).chain(RANDOM).chain(ZLIB).chain(ICONV) {
        symbols.push((name, begin(&mut code)));
        // mov r10, rcx (四つめの引数。syscall は RCX を壊す) ; 呼び出し ; ret
        code.extend_from_slice(&[0x49, 0x89, 0xCA]);
        host(&mut code, function);
        code.push(0xC3);
    }
    let unidentified = begin(&mut code);
    host(&mut code, Function::UnidentifiedMath);
    code.push(0xC3);
    symbols.extend(UNIDENTIFIED.iter().map(|name| (*name, unidentified)));
    symbols.push((b"_mmap", begin(&mut code)));
    map(&mut code);
    for (name, offset) in [(&b"__NSGetArgc"[..], COUNT), (b"__NSGetArgv", ARGUMENTS), (b"__NSGetEnviron", ENVIRONMENT)] {
        symbols.push((name, begin(&mut code)));
        address(&mut code, offset);
    }
    symbols.push((b"_pthread_once", begin(&mut code)));
    threads::once(&mut code);
    symbols.push((b"_pthread_create", begin(&mut code)));
    threads::create(&mut code);
    symbols.push((b"_pipe", begin(&mut code)));
    pipe(&mut code);
    symbols.push((TRAMPOLINE, begin(&mut code)));
    trampoline(&mut code);
    symbols.push((CRASH, begin(&mut code)));
    code.extend_from_slice(&[0x0F, 0x0B]);
    symbols.push((b"__tlv_bootstrap", begin(&mut code)));
    threads::variable(&mut code);
    for (name, first) in UNWINDING {
        symbols.push((name, begin(&mut code)));
        unwinding(&mut code, first);
    }
    symbols.push((SORT, begin(&mut code)));
    sort(&mut code);
    symbols.push((HASH_SEARCH, begin(&mut code)));
    hash_search(&mut code);
    // 遅い束縛の番地は始める前に全て書くので、束ねる役の関数は呼ばれない
    symbols.push((BINDER, begin(&mut code)));
    code.extend_from_slice(&[0x0F, 0x0B]);
    let mut data = vec![0; GUARD.1];
    data.extend_from_slice(&GUARD_VALUE.to_le_bytes());
    symbols.push((GUARD.0, PAGE.saturating_add(GUARD.1)));
    data.resize(ENVIRONMENT.saturating_add(8), 0);
    symbols.push((b"_environ", PAGE.saturating_add(ENVIRONMENT)));
    data.resize(RUNES, 0);
    data.extend_from_slice(&ctype::locale());
    symbols.push((b"__DefaultRuneLocale", PAGE.saturating_add(RUNES)));
    let mut streams = [(0, 0); 2];
    for ((slot, stream), (name, descriptor)) in (0_usize..).zip(&mut streams).zip(STREAMS) {
        let pointer = POINTERS.saturating_add(slot.saturating_mul(8));
        let file = FILES.saturating_add(slot.saturating_mul(FILE));
        // (データの頁の中なので、始まりからの距離は下の二バイトが全て)
        let [low, high, ..] = PAGE.saturating_add(file).to_le_bytes();
        let address = base.wrapping_add(u64::from(u16::from_le_bytes([low, high])));
        *stream = (address, descriptor);
        for (to, from) in data.iter_mut().skip(pointer).zip(address.to_le_bytes()) {
            *to = from;
        }
        if let Some(number) = data.get_mut(file.saturating_add(DESCRIPTOR)) {
            *number = descriptor;
        }
        symbols.push((name, PAGE.saturating_add(pointer)));
    }
    // 標準入力の `FILE` (記述子の番号は 0 のまま)
    let (name, pointer, file) = INPUT;
    let [low, high, ..] = PAGE.saturating_add(file).to_le_bytes();
    let input = base.wrapping_add(u64::from(u16::from_le_bytes([low, high])));
    for (to, from) in data.iter_mut().skip(pointer).zip(input.to_le_bytes()) {
        *to = from;
    }
    symbols.push((name, PAGE.saturating_add(pointer)));
    // 変数を取り込まないブロックの `isa`。番地を比べるだけなので、中身は 0
    let block = data.len();
    data.resize(block.saturating_add(8), 0);
    symbols.push((b"__NSConcreteGlobalBlock", PAGE.saturating_add(block)));
    let stacked = data.len();
    data.resize(stacked.saturating_add(8), 0);
    symbols.push((b"__NSConcreteStackBlock", PAGE.saturating_add(stacked)));
    // main の戻り先: mov edi, eax ; call exit
    let main_return = begin(&mut code);
    code.extend_from_slice(&[0x89, 0xC7, 0xE8]);
    let exit = symbols.iter().find(|(name, _)| *name == b"_exit").map(|(_, at)| *at).absent(Absent::NotFound, aborting);
    jump(&mut code, exit);
    Library { code, data, symbols, streams, input, main_return }
}

#[cfg(test)]
mod tests;
