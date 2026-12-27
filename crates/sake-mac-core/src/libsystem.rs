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

/// 頁の大きさ。データの頁は、コードの始まりからこれだけ後ろ。
pub const PAGE: usize = 0x1000;

/// システムコールの種類 (BSD) の印。
const BSD: u32 = 0x200_0000;

/// システムコールをそのまま呼ぶ関数の、C から見た名前と番号。
///
/// (`_exit` は C の `exit`、`__exit` は C の `_exit`。C の `exit` は `atexit` の関数を後に足した順に呼び、stdio の溜めた分を
/// 書いてから終わる)
pub const WRAPPERS: [(&[u8], u16); 19] = [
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
];

/// `lseek` は 64 ビットの位置を返す。
const LSEEK: (&[u8], u16) = (b"_lseek", 199);
/// ソケットと、記述子を待つ呼び出し。引数は六つまでで、四つめから先は C の呼び出しのレジスタのまま渡る。
const SOCKETS: [(&[u8], u16); 16] = [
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
const UNADDRESSED: [(&[u8], u16); 2] = [(b"_send", 133), (b"_recv", 29)];

/// `errno` の番地を返す関数の名前。
const ERROR: &[u8] = b"___error";
/// 自分を SIGABRT で終わらせる二つの名前。`__stack_chk_fail` は、番人の値が変わっていた関数が呼ぶ。
const ABORTS: [&[u8]; 2] = [b"_abort", b"___stack_chk_fail"];
/// `qsort` の名前。
const SORT: &[u8] = b"_qsort";
/// 古い形の表の実行ファイルが取り込む、遅い束縛をする関数の名前。
const BINDER: &[u8] = b"dyld_stub_binder";
/// 番人の値の名前と、データの頁の中の位置。
const GUARD: (&[u8], usize) = (b"___stack_chk_guard", 8);
/// 番人の値。macOS は実行のたびに乱数で決めるので、値を当てにするプログラムは無い。下のバイトは 0 (文字列の書き込みが越えられない)。
const GUARD_VALUE: u64 = 0x5A3C_96F1_D2B4_7800;

/// ホストを呼ぶ関数の名前と、呼び出し。
const HOSTED: [(&[u8], Function); 64] = [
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
];
/// `pthread_once`: 制御の語 (署名の後ろ) が 1 でなければ 1 にして初期化の関数を呼び、0 を返す。
const ONCE: (&[u8], &[u8]) = (
    b"_pthread_once",
    &[
        0x83, 0x7F, 0x08, 0x01, // cmp dword [rdi+8], 1
        0x74, 0x11, // je done
        0xC7, 0x47, 0x08, 0x01, 0x00, 0x00, 0x00, // mov dword [rdi+8], 1
        0x48, 0x83, 0xEC, 0x08, // sub rsp, 8
        0xFF, 0xD6, // call rsi
        0x48, 0x83, 0xC4, 0x08, // add rsp, 8
        0x31, 0xC0, // done: xor eax, eax
        0xC3,
    ],
);
/// `___chkstk_darwin`: RAX バイト下のスタックまで頁ごとに触れる。レジスタは変えない。
const CHKSTK: (&[u8], &[u8]) = (
    b"___chkstk_darwin",
    &[
        0x51, // push rcx
        0x50, // push rax
        0x48, 0x8D, 0x4C, 0x24, 0x18, // lea rcx, [rsp + 24] (呼んだ側の RSP)
        0x48, 0x3D, 0x00, 0x10, 0x00, 0x00, // cmp rax, 4096
        0x72, 0x12, // jb 残り
        0x48, 0x81, 0xE9, 0x00, 0x10, 0x00, 0x00, // sub rcx, 4096
        0x48, 0x85, 0x09, // test [rcx], rcx
        0x48, 0x2D, 0x00, 0x10, 0x00, 0x00, // sub rax, 4096
        0xEB, 0xE6, // jmp 頁の繰り返し
        0x48, 0x29, 0xC1, // sub rcx, rax
        0x48, 0x85, 0x09, // test [rcx], rcx
        0x58, // pop rax
        0x59, // pop rcx
        0xC3, // ret
    ],
);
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
/// `_DefaultRuneLocale` を置く位置。
const RUNES: usize = ENVIRONMENT + 8;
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
}

/// 次の命令の位置 `after` から、データの頁の先頭 (`errno`) までの距離。
const fn to_errno(after: usize) -> [u8; 4] {
    // (コードは一枚の頁に収まるので、距離は一頁より小さく、下の四バイトが全て)
    let [a, b, c, d, ..] = PAGE.saturating_sub(after).to_le_bytes();
    [a, b, c, d]
}

/// `__maskrune(rune, mask)`: C のロケールでは 256 より前の文字の種類と `mask` の論理積で、他は 0。
fn maskrune(code: &mut Vec<u8>) {
    // xor eax, eax ; cmp edi, 256 ; jae done ; lea rcx, [rip + __runetype]
    code.extend_from_slice(&[0x31, 0xC0, 0x81, 0xFF, 0x00, 0x01, 0x00, 0x00, 0x73, 0x0E, 0x48, 0x8D, 0x0D]);
    let after = code.len().saturating_add(4);
    let [a, b, c, d, ..] = PAGE.saturating_add(RUNES).saturating_add(ctype::TYPES).saturating_sub(after).to_le_bytes();
    code.extend_from_slice(&[a, b, c, d]);
    // mov edi, edi ; mov eax, [rcx + rdi * 4] ; and eax, esi ; done: ret
    code.extend_from_slice(&[0x89, 0xFF, 0x8B, 0x04, 0xB9, 0x21, 0xF0, 0xC3]);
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

/// C の `exit` の、システムコールの前: `atexit` の関数が無くなるまで呼び、stdio の溜めた分を書く。状態は EBX に持つ
/// (呼び出しの時の RSP は 16 の倍数)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn exit(code: &mut Vec<u8>) {
    // push rbx ; mov ebx, edi
    code.extend_from_slice(&[0x53, 0x89, 0xFB]);
    // 繰り返し: 次の関数を受け取る ; test rax, rax ; jz 抜ける ; call rax ; jmp 繰り返し
    host(code, Function::NextHandler);
    code.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x04, 0xFF, 0xD0, 0xEB, 0xF0]);
    host(code, Function::Flush);
    // mov edi, ebx
    code.extend_from_slice(&[0x89, 0xDF]);
}

/// `qsort`: 並べる順と入れ替えは実行の側が持ち、比較関数はここから呼ぶ (RBX は積むだけで、呼び出しの時の RSP を 16 の
/// 倍数にする)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn sort(code: &mut Vec<u8>) {
    // push rbx ; mov r10, rcx
    code.extend_from_slice(&[0x53, 0x49, 0x89, 0xCA]);
    host(code, Function::Sort);
    // 繰り返し: test rax, rax ; jz 抜ける ; call rax ; mov edi, eax ; 次の比較 ; jmp 繰り返し
    code.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x0D, 0xFF, 0xD0, 0x89, 0xC7]);
    host(code, Function::Sorted);
    // jmp 繰り返し ; pop rbx ; ret
    code.extend_from_slice(&[0xEB, 0xEE, 0x5B, 0xC3]);
}

/// 関数の始まりを 16 バイトに揃え、その位置を返す (間は `int3`)。
#[flux_rs::spec(fn(&mut Vec<u8>) -> usize)]
fn begin(code: &mut Vec<u8>) -> usize {
    code.resize(code.len().next_multiple_of(16), 0xCC);
    code.len()
}

/// `isatty`: 端末の設定を読めれば 1、読めなければ 0 で `errno` を書く。
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn isatty(code: &mut Vec<u8>) {
    code.extend_from_slice(&[
        0x48, 0x83, 0xEC, 0x58, // sub rsp, 88 (struct termios の 72 バイトと揃え)
        0xBE, 0x13, 0x74, 0x48, 0x40, // mov esi, TIOCGETA
        0x48, 0x89, 0xE2, // mov rdx, rsp
        0xB8, 54, 0, 0, 2, 0x0F, 0x05, // mov eax, ioctl ; syscall
        0x72, 0x0A, // jc 失敗
        0xB8, 1, 0, 0, 0, // mov eax, 1
        0x48, 0x83, 0xC4, 0x58, 0xC3, // add rsp, 88 ; ret
        0x89, 0x05, // mov [errno], eax
    ]);
    let after = code.len().saturating_add(4);
    code.extend_from_slice(&to_errno(after));
    // xor eax, eax ; add rsp, 88 ; ret
    code.extend_from_slice(&[0x31, 0xC0, 0x48, 0x83, 0xC4, 0x58, 0xC3]);
}

/// ホストの呼び出し `function` を足す。
#[flux_rs::spec(fn(&mut Vec<u8>, Function))]
fn host(code: &mut Vec<u8>, function: Function) {
    // mov eax, 番号 ; syscall
    code.push(0xB8);
    code.extend_from_slice(&function.number().to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x05]);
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
    for (name, bytes) in strings::FUNCTIONS.into_iter().chain([CHKSTK, (b"____chkstk_darwin", CHKSTK.1), ONCE]) {
        symbols.push((name, begin(&mut code)));
        code.extend_from_slice(bytes);
    }
    let aborting = at;
    for (name, plain) in strings::CHECKED {
        let target = symbols.iter().find(|(known, _)| *known == plain).map(|(_, at)| *at).absent(Absent::NotFound, aborting);
        symbols.push((name, begin(&mut code)));
        checked(&mut code, target, aborting);
    }
    symbols.push((b"___maskrune", begin(&mut code)));
    maskrune(&mut code);
    for (name, function) in HOSTED {
        symbols.push((name, begin(&mut code)));
        // mov r10, rcx (四つめの引数。syscall は RCX を壊す) ; 呼び出し ; ret
        code.extend_from_slice(&[0x49, 0x89, 0xCA]);
        host(&mut code, function);
        code.push(0xC3);
    }
    symbols.push((SORT, begin(&mut code)));
    sort(&mut code);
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
    // main の戻り先: mov edi, eax ; call exit
    let main_return = begin(&mut code);
    code.extend_from_slice(&[0x89, 0xC7, 0xE8]);
    let exit = symbols.iter().find(|(name, _)| *name == b"_exit").map(|(_, at)| *at).absent(Absent::NotFound, aborting);
    jump(&mut code, exit);
    Library { code, data, symbols, streams, input, main_return }
}

#[cfg(test)]
mod tests;
