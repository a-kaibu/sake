//! libSystem の関数の機械語を組み立てる。

use crate::ctype;
use crate::stdio::Function;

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
    // 失敗: mov [rip+errno], eax ; mov rax, -1 ; ret
    code.extend_from_slice(&[0x89, 0x05]);
    let after = code.len().saturating_add(4);
    code.extend_from_slice(&to_errno(after));
    code.extend_from_slice(&[0x48, 0xC7, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF, 0xC3]);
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

/// `kill(getpid(), SIGABRT)` を足す。戻らないので、後は `ud2`。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn abort(code: &mut Vec<u8>) {
    // mov eax, getpid ; syscall ; mov edi, eax ; mov esi, SIGABRT ; mov edx, 1 (POSIX の kill)
    code.extend_from_slice(&[0xB8, 20, 0, 0, 2, 0x0F, 0x05, 0x89, 0xC7, 0xBE, 6, 0, 0, 0, 0xBA, 1, 0, 0, 0]);
    // mov eax, kill ; syscall ; ud2
    code.extend_from_slice(&[0xB8, 37, 0, 0, 2, 0x0F, 0x05, 0x0F, 0x0B]);
}

/// `raise(signal)`: `kill(getpid(), signal)`。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn raise(code: &mut Vec<u8>) {
    // mov esi, edi ; mov eax, getpid ; syscall ; mov edi, eax ; mov edx, 1 (POSIX の kill)
    code.extend_from_slice(&[0x89, 0xFE, 0xB8, 20, 0, 0, 2, 0x0F, 0x05, 0x89, 0xC7, 0xBA, 1, 0, 0, 0]);
    wrapper(code, 37);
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
