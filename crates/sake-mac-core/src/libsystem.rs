//! 自前の libSystem: システムコールを呼ぶ関数と文字列の関数の機械語と、その使うデータ。
//!
//! 一枚のコードの頁と、その次の一枚のデータの頁 (`errno` とスタックの番人の値) に置く。番地は命令の位置からの距離で指すので、置く番地に
//! よらず同じバイト列になる。
//!
//! macOS のシステムコールは、失敗なら桁上げの旗を立てて RAX に errno を返す。C の関数は errno へ書いて -1 を返す。

use crate::strings;

/// 頁の大きさ。データの頁は、コードの始まりからこれだけ後ろ。
pub const PAGE: usize = 0x1000;

/// システムコールの種類 (BSD) の印。
const BSD: u32 = 0x200_0000;

/// システムコールをそのまま呼ぶ関数の、C から見た名前と番号。
///
/// (`_exit` は C の `exit`、`__exit` は C の `_exit`。C の `exit` は終わる前に `atexit` の関数と stdio の書き出しを
/// するが、この libSystem にはそのどちらを使う関数も無く、使うプログラムは名前が解けずに始まらない)
pub const WRAPPERS: [(&[u8], u16); 17] = [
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
];

/// `lseek` は 64 ビットの位置を返す。
const LSEEK: (&[u8], u16) = (b"_lseek", 199);

/// `errno` の番地を返す関数の名前。
const ERROR: &[u8] = b"___error";
/// 自分を SIGABRT で終わらせる二つの名前。`__stack_chk_fail` は、番人の値が変わっていた関数が呼ぶ。
const ABORTS: [&[u8]; 2] = [b"_abort", b"___stack_chk_fail"];
/// 古い形の表の実行ファイルが取り込む、遅い束縛をする関数の名前。
const BINDER: &[u8] = b"dyld_stub_binder";
/// 番人の値の名前と、データの頁の中の位置。
const GUARD: (&[u8], usize) = (b"___stack_chk_guard", 8);
/// 番人の値。macOS は実行のたびに乱数で決めるので、値を当てにするプログラムは無い。下のバイトは 0 (文字列の書き込みが越えられない)。
const GUARD_VALUE: u64 = 0x5A3C_96F1_D2B4_7800;

/// コードの頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    /// コードの頁の先頭からのバイト列。
    pub code: Vec<u8>,
    /// データの頁の初めの中身 (後ろは 0)。
    pub data: Vec<u8>,
    /// 名前と、コードの先頭からの位置 (データの名前は [`PAGE`] より後ろ)。
    pub symbols: Vec<(&'static [u8], usize)>,
    /// `main` が戻る先の位置: 戻り値で `exit` する。
    pub main_return: usize,
}

impl Library {
    /// `name` の関数の位置。
    ///
    /// # 契約
    /// - 後: この libSystem にある名前なら、コードの先頭からの位置 @test(every_function_makes_its_call)
    ///
    /// 篩型で絞らない: どの名前でも (無ければ None)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<usize> {
        self.symbols.iter().find(|(known, _)| *known == name).map(|(_, at)| *at)
    }
}

/// 次の命令の位置 `after` から、データの頁の先頭 (`errno`) までの距離。
const fn to_errno(after: usize) -> [u8; 4] {
    // (コードは一枚の頁に収まるので、距離は一頁より小さく、下の四バイトが全て)
    let [a, b, c, d, ..] = PAGE.saturating_sub(after).to_le_bytes();
    [a, b, c, d]
}

/// システムコール `number` を呼ぶ C の関数を足す。
#[flux_rs::spec(fn(&mut Vec<u8>, u16))]
fn wrapper(code: &mut Vec<u8>, number: u16) {
    // mov r10, rcx (四つめの引数はシステムコールでは R10) ; mov eax, 番号
    code.extend_from_slice(&[0x49, 0x89, 0xCA, 0xB8]);
    code.extend_from_slice(&(BSD | u32::from(number)).to_le_bytes());
    // syscall ; jb 失敗 ; ret
    code.extend_from_slice(&[0x0F, 0x05, 0x72, 0x01, 0xC3]);
    // 失敗: mov [rip+errno], eax ; mov rax, -1 ; ret
    code.extend_from_slice(&[0x89, 0x05]);
    let after = code.len().saturating_add(4);
    code.extend_from_slice(&to_errno(after));
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF, 0xC3]);
}

/// 関数の始まりを 16 バイトに揃え、その位置を返す (間は `int3`)。
#[flux_rs::spec(fn(&mut Vec<u8>) -> usize)]
fn begin(code: &mut Vec<u8>) -> usize {
    code.resize(code.len().next_multiple_of(16), 0xCC);
    code.len()
}

/// `kill(getpid(), SIGABRT)` を足す。戻らないので、後は `ud2`。
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn abort(code: &mut Vec<u8>) {
    // mov eax, getpid ; syscall ; mov edi, eax ; mov esi, SIGABRT ; mov edx, 1 (POSIX の kill)
    code.extend_from_slice(&[0xB8, 20, 0, 0, 2, 0x0F, 0x05, 0x89, 0xC7, 0xBE, 6, 0, 0, 0, 0xBA, 1, 0, 0, 0]);
    // mov eax, kill ; syscall ; ud2
    code.extend_from_slice(&[0xB8, 37, 0, 0, 2, 0x0F, 0x05, 0x0F, 0x0B]);
}

/// 三つめの引数 (長さ) が四つめの引数 (行き先の大きさ) を超えなければ `target` へ、超えれば `abort` へ飛ぶ。
#[flux_rs::spec(fn(&mut Vec<u8>, usize, usize))]
fn checked(code: &mut Vec<u8>, target: usize, abort: usize) {
    // cmp rcx, rdx ; jb abort ; jmp target
    code.extend_from_slice(&[0x48, 0x39, 0xD1, 0x0F, 0x82]);
    jump(code, abort);
    code.push(0xE9);
    jump(code, target);
}

/// 今の位置の 4 バイトに、次の命令から `to` までの距離を書く (後ろへ戻る距離は負で、2 の補数)。
#[flux_rs::spec(fn(&mut Vec<u8>, usize))]
fn jump(code: &mut Vec<u8>, to: usize) {
    let after = code.len().saturating_add(4);
    let [a, b, c, d, ..] = to.wrapping_sub(after).to_le_bytes();
    code.extend_from_slice(&[a, b, c, d]);
}

/// libSystem を作る。
///
/// # 契約
/// - 後: [`WRAPPERS`] と `_lseek`・`___error`・`_abort`・`___stack_chk_fail` の関数と `main` の戻り先を持つ一枚の頁に収まるコードと、番人の値を持つデータ @test(every_function_makes_its_call)
#[must_use]
#[flux_rs::spec(fn() -> Library)]
pub fn library() -> Library {
    let mut code = Vec::new();
    let mut symbols = Vec::new();
    for (name, number) in WRAPPERS.into_iter().chain([LSEEK]) {
        symbols.push((name, begin(&mut code)));
        wrapper(&mut code, number);
    }
    // ___error: lea rax, [rip+errno] ; ret
    symbols.push((ERROR, begin(&mut code)));
    code.extend_from_slice(&[0x48, 0x8D, 0x05]);
    let after = code.len().saturating_add(4);
    code.extend_from_slice(&to_errno(after));
    code.push(0xC3);
    let at = begin(&mut code);
    abort(&mut code);
    symbols.extend(ABORTS.map(|name| (name, at)));
    for (name, bytes) in strings::FUNCTIONS {
        symbols.push((name, begin(&mut code)));
        code.extend_from_slice(bytes);
    }
    let aborting = at;
    for (name, plain) in strings::CHECKED {
        let target = symbols.iter().find(|(known, _)| *known == plain).map_or(aborting, |(_, at)| *at);
        symbols.push((name, begin(&mut code)));
        checked(&mut code, target, aborting);
    }
    // 遅い束縛の番地は始める前に全て書くので、束ねる役の関数は呼ばれない
    symbols.push((BINDER, begin(&mut code)));
    code.extend_from_slice(&[0x0F, 0x0B]);
    let mut data = vec![0; GUARD.1];
    data.extend_from_slice(&GUARD_VALUE.to_le_bytes());
    symbols.push((GUARD.0, PAGE.saturating_add(GUARD.1)));
    // main の戻り先: mov edi, eax ; mov eax, exit ; syscall
    let main_return = begin(&mut code);
    code.extend_from_slice(&[0x89, 0xC7, 0xB8, 0x01, 0x00, 0x00, 0x02, 0x0F, 0x05]);
    Library { code, data, symbols, main_return }
}

#[cfg(test)]
mod tests;
