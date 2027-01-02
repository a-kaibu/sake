//! libSystem の関数の機械語を組み立てる。

use crate::ctype;
use crate::stdio::{Function, Spawning, Unwind, Hashing};
use sake_mac_unwind::CONTEXT;

use super::{BSD, PAGE, RUNES};

/// `___chkstk_darwin`: RAX バイト下のスタックまで頁ごとに触れる。レジスタは変えない。
pub(super) const CHKSTK: (&[u8], &[u8]) = (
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

/// データの頁の `offset` の番地を返す。
#[flux_rs::spec(fn(&mut Vec<u8>, usize))]
pub(super) fn address(code: &mut Vec<u8>, offset: usize) {
    // lea rax, [rip+距離] ; ret
    code.extend_from_slice(&[0x48, 0x8D, 0x05]);
    let after = code.len().saturating_add(4);
    // (コードは四枚の頁に収まるので、距離は下の四バイトが全て)
    let [a, b, c, d, ..] = PAGE.saturating_add(offset).saturating_sub(after).to_le_bytes();
    code.extend_from_slice(&[a, b, c, d, 0xC3]);
}

/// 次の命令の位置 `after` から、データの頁の先頭 (`errno`) までの距離。
pub(super) const fn to_errno(after: usize) -> [u8; 4] {
    // (コードは一枚の頁に収まるので、距離は一頁より小さく、下の四バイトが全て)
    let [a, b, c, d, ..] = PAGE.saturating_sub(after).to_le_bytes();
    [a, b, c, d]
}

/// `__maskrune(rune, mask)`: C のロケールでは 256 より前の文字の種類と `mask` の論理積で、他は 0。
pub(super) fn maskrune(code: &mut Vec<u8>) {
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
pub(super) fn wrapper(code: &mut Vec<u8>, number: u16) {
    // mov r10, rcx (四つめの引数はシステムコールでは R10) ; mov eax, 番号
    code.extend_from_slice(&[0x49, 0x89, 0xCA, 0xB8]);
    code.extend_from_slice(&(BSD | u32::from(number)).to_le_bytes());
    // syscall ; jb 失敗 ; ret
    code.extend_from_slice(&[0x0F, 0x05, 0x72, 0x01, 0xC3]);
    failed(code);
}

/// `mmap`: カーネルを呼ぶ前に、長さが 0 か、ファイルの位置がページの境でなければ EINVAL で失敗する (macOS の
/// libSystem がする確認で、システムコールはどちらも受ける)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn map(code: &mut Vec<u8>) {
    // test rsi, rsi ; jz 失敗 ; test r9, 0xFFF ; jz 呼ぶ
    code.extend_from_slice(&[0x48, 0x85, 0xF6, 0x74, 0x09, 0x49, 0xF7, 0xC1, 0xFF, 0x0F, 0x00, 0x00, 0x74, 0x12]);
    // 失敗: mov dword [rip+errno], 22
    code.extend_from_slice(&[0xC7, 0x05]);
    let after = code.len().saturating_add(8);
    code.extend_from_slice(&to_errno(after));
    code.extend_from_slice(&[22, 0, 0, 0]);
    // mov rax, -1 ; ret ; 呼ぶ:
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF, 0xC3]);
    wrapper(code, 197);
}

/// C の `exit` の、システムコールの前: `atexit` の関数が無くなるまで呼び、stdio の溜めた分を書く。状態は EBX に持つ
/// (呼び出しの時の RSP は 16 の倍数)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn exit(code: &mut Vec<u8>) {
    // push rbx ; mov ebx, edi
    code.extend_from_slice(&[0x53, 0x89, 0xFB]);
    until_none(code, Function::NextTlvHandler);
    until_none(code, Function::NextHandler);
    host(code, Function::Flush);
    // mov edi, ebx
    code.extend_from_slice(&[0x89, 0xDF]);
}

/// ホストの `next` が 0 を返すまで、返した関数を呼び続ける (関数の引数は `next` が置く)。
#[flux_rs::spec(fn(&mut Vec<u8>, Function))]
pub(super) fn until_none(code: &mut Vec<u8>, next: Function) {
    // 繰り返し: 次の関数を受け取る ; test rax, rax ; jz 抜ける ; call rax ; jmp 繰り返し
    host(code, next);
    code.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x04, 0xFF, 0xD0, 0xEB, 0xF0]);
}

/// `fork`: `pthread_atfork` の関数を呼んでから分かれ、親と子でそれぞれの関数を呼ぶ。RBX は呼んだ数、R12 は `fork` の答え。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn fork(code: &mut Vec<u8>) {
    // push rbx ; push r12 ; sub rsp, 8 (呼び出しの時の RSP を 16 の倍数にする)
    code.extend_from_slice(&[0x53, 0x41, 0x54, 0x48, 0x83, 0xEC, 0x08]);
    counted(code, Function::Spawning(Spawning::BeforeFork));
    host(code, Function::Spawning(Spawning::Fork));
    // mov r12, rax ; test eax, eax ; jz 子
    code.extend_from_slice(&[0x49, 0x89, 0xC4, 0x85, 0xC0, 0x74, 0x00]);
    let to_child = code.len();
    counted(code, Function::Spawning(Spawning::AfterForkParent));
    // jmp 終わり
    code.extend_from_slice(&[0xEB, 0x00]);
    let to_end = code.len();
    counted(code, Function::Spawning(Spawning::AfterForkChild));
    for (from, to) in [(to_child, to_end), (to_end, code.len())] {
        let [distance, ..] = to.saturating_sub(from).to_le_bytes();
        if let Some(byte) = code.get_mut(from.saturating_sub(1)) {
            *byte = distance;
        }
    }
    // mov rax, r12 ; add rsp, 8 ; pop r12 ; pop rbx ; ret
    code.extend_from_slice(&[0x4C, 0x89, 0xE0, 0x48, 0x83, 0xC4, 0x08, 0x41, 0x5C, 0x5B, 0xC3]);
}

/// ホストの `next` が 0 を返すまで、0 から数えた番号を渡して返した関数を呼び続ける。
#[flux_rs::spec(fn(&mut Vec<u8>, Function))]
fn counted(code: &mut Vec<u8>, next: Function) {
    // xor ebx, ebx
    code.extend_from_slice(&[0x31, 0xDB]);
    let top = code.len();
    // mov edi, ebx
    code.extend_from_slice(&[0x89, 0xDF]);
    host(code, next);
    // test rax, rax ; jz 抜ける ; inc ebx ; call rax ; jmp 繰り返し
    code.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x06, 0xFF, 0xC3, 0xFF, 0xD0, 0xEB, 0x00]);
    let [back, ..] = code.len().saturating_sub(top).to_le_bytes();
    if let Some(byte) = code.last_mut() {
        *byte = back.wrapping_neg();
    }
}

/// `qsort`: 並べる順と入れ替えは実行の側が持ち、比較関数はここから呼ぶ (RBX は積むだけで、呼び出しの時の RSP を 16 の
/// 倍数にする)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn sort(code: &mut Vec<u8>) {
    // push rbx ; mov r10, rcx
    code.extend_from_slice(&[0x53, 0x49, 0x89, 0xCA]);
    host(code, Function::Sort);
    // 繰り返し: test rax, rax ; jz 抜ける ; call rax ; mov edi, eax ; 次の比較 ; jmp 繰り返し
    code.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x0D, 0xFF, 0xD0, 0x89, 0xC7]);
    host(code, Function::Sorted);
    // jmp 繰り返し ; pop rbx ; ret
    code.extend_from_slice(&[0xEB, 0xEE, 0x5B, 0xC3]);
}

/// `hash_search(table, key, datum, replace)`: ホストが表を探し、置き換えの関数を呼ぶなら呼んでから、ホストが書き込む。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn hash_search(code: &mut Vec<u8>) {
    // sub rsp, 8 (呼び出しの時の RSP は 16 の倍数) ; mov r10, rcx
    code.extend_from_slice(&[0x48, 0x83, 0xEC, 0x08, 0x49, 0x89, 0xCA]);
    host(code, Function::Hashing(Hashing::Find));
    // test rax, rax ; jz 呼ばない ; call rax
    code.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x02, 0xFF, 0xD0]);
    host(code, Function::Hashing(Hashing::Store));
    // add rsp, 8 ; ret
    code.extend_from_slice(&[0x48, 0x83, 0xC4, 0x08, 0xC3]);
}

/// ゲストの関数を呼びながら巻き戻す `_Unwind_*`: rsp に枠の控えの場所を取り、ホストの返す関数を呼んで答えを返すのを
/// 続ける。終わりには、ホストがレジスタと命令の番地を置き直して、ここへは戻らない。
#[flux_rs::spec(fn(&mut Vec<u8>, Function))]
pub(super) fn unwinding(code: &mut Vec<u8>, first: Function) {
    // push rbx ; sub rsp, 控えの大きさ (呼び出しの時の RSP は 16 の倍数)
    code.extend_from_slice(&[0x53, 0x48, 0x81, 0xEC]);
    let [a, b, c, d, ..] = CONTEXT.to_le_bytes();
    code.extend_from_slice(&[a, b, c, d]);
    host(code, first);
    // 繰り返し: call rax ; mov edi, eax ; 答えを返して次の関数を受け取る ; jmp 繰り返し
    let top = code.len();
    code.extend_from_slice(&[0xFF, 0xD0, 0x89, 0xC7]);
    host(code, Function::Unwind(Unwind::Answered));
    code.push(0xEB);
    let back = code.len().saturating_add(1).saturating_sub(top);
    let [low, ..] = back.to_le_bytes();
    code.push(low.wrapping_neg());
}

/// 関数の始まりを 16 バイトに揃え、その位置を返す (間は `int3`)。
#[flux_rs::spec(fn(&mut Vec<u8>) -> usize)]
pub(super) fn begin(code: &mut Vec<u8>) -> usize {
    code.resize(code.len().next_multiple_of(16), 0xCC);
    code.len()
}

/// `isatty`: 端末の設定を読めれば 1、読めなければ 0 で `errno` を書く。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn isatty(code: &mut Vec<u8>) {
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
pub(super) fn host(code: &mut Vec<u8>, function: Function) {
    // mov eax, 番号 ; syscall
    code.push(0xB8);
    code.extend_from_slice(&function.number().to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x05]);
}

/// macOS の `abort` の終わり方を足す: SIGABRT だけを通して自分へ送り、ハンドラが戻れば既定の動作にしてもう一度送る。
/// 戻らないので、後は `ud2`。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn abort(code: &mut Vec<u8>) {
    // sub rsp, 16 ; mov rsi, rsp ; xor edx, edx ; mov dword [rsp], SIGABRT のほかの全て ; mov edi, SIG_SETMASK
    code.extend_from_slice(&[0x48, 0x83, 0xEC, 0x10, 0x48, 0x89, 0xE6, 0x31, 0xD2, 0xC7, 0x04, 0x24, 0xDF, 0xFF, 0xFF, 0xFF, 0xBF, 3, 0, 0, 0]);
    // mov eax, sigprocmask ; syscall
    code.extend_from_slice(&[0xB8, 48, 0, 0, 2, 0x0F, 0x05]);
    let raise_abort = [0x31, 0xFF, 0xBE, 6, 0, 0, 0, 0xB8, 0x48, 0x01, 0, 2, 0x0F, 0x05];
    code.extend_from_slice(&raise_abort);
    // mov qword [rsp], 0 ; mov qword [rsp+8], 0 ; mov rsi, rsp ; xor edx, edx ; mov edi, SIGABRT ; sigaction
    code.extend_from_slice(&[0x48, 0xC7, 0x04, 0x24, 0, 0, 0, 0, 0x48, 0xC7, 0x44, 0x24, 0x08, 0, 0, 0, 0, 0x48, 0x89, 0xE6, 0x31, 0xD2, 0xBF, 6, 0, 0, 0]);
    code.extend_from_slice(&[0xB8, 46, 0, 0, 2, 0x0F, 0x05]);
    code.extend_from_slice(&raise_abort);
    code.extend_from_slice(&[0x0F, 0x0B]);
}

/// `pipe(int fd[2])`: システムコールは読む側を RAX、書く側を RDX で返すので、配列に置いて 0 を返す。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn pipe(code: &mut Vec<u8>) {
    // push rdi ; mov eax, pipe ; syscall ; pop rdi ; jb 失敗 ; mov [rdi], eax ; mov [rdi+4], edx ; xor eax, eax ; ret
    code.extend_from_slice(&[0x57, 0xB8, 42, 0, 0, 2, 0x0F, 0x05, 0x5F, 0x72, 0x08, 0x89, 0x07, 0x89, 0x57, 0x04, 0x31, 0xC0, 0xC3]);
    failed(code);
}

/// 失敗の終わり方: mov [rip+errno], eax ; mov rax, -1 ; ret
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn failed(code: &mut Vec<u8>) {
    code.extend_from_slice(&[0x89, 0x05]);
    let after = code.len().saturating_add(4);
    code.extend_from_slice(&to_errno(after));
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF, 0xC3]);
}

/// `raise(signal)`: 自分のスレッドへ送る (`__pthread_kill`。スレッドの欄はこの libSystem では 0)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn raise(code: &mut Vec<u8>) {
    // mov esi, edi ; xor edi, edi
    code.extend_from_slice(&[0x89, 0xFE, 0x31, 0xFF]);
    wrapper(code, 328);
}

/// ハンドラの戻り先: `sigreturn` に、スタックの形の底の欄に置いた `ucontext` の番地を渡す。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn trampoline(code: &mut Vec<u8>) {
    // mov rdi, [rsp+8] ; mov eax, sigreturn ; syscall ; ud2
    code.extend_from_slice(&[0x48, 0x8B, 0x7C, 0x24, 0x08, 0xB8, 184, 0, 0, 2, 0x0F, 0x05, 0x0F, 0x0B]);
}

/// 三つめの引数 (長さ) が四つめの引数 (行き先の大きさ) を超えなければ `target` へ、超えれば `abort` へ飛ぶ。
#[flux_rs::spec(fn(&mut Vec<u8>, usize, usize))]
pub(super) fn checked(code: &mut Vec<u8>, target: usize, abort: usize) {
    // cmp rcx, rdx ; jb abort ; jmp target
    code.extend_from_slice(&[0x48, 0x39, 0xD1, 0x0F, 0x82]);
    jump(code, abort);
    code.push(0xE9);
    jump(code, target);
}

/// 今の位置の 4 バイトに、次の命令から `to` までの距離を書く (後ろへ戻る距離は負で、2 の補数)。
#[flux_rs::spec(fn(&mut Vec<u8>, usize))]
pub(super) fn jump(code: &mut Vec<u8>, to: usize) {
    let after = code.len().saturating_add(4);
    let [a, b, c, d, ..] = to.wrapping_sub(after).to_le_bytes();
    code.extend_from_slice(&[a, b, c, d]);
}
