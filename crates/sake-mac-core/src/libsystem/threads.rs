//! libSystem のスレッドの関数の機械語。

use crate::stdio::Function;

use super::code::{host, until_none};

/// `pthread_once`: 制御の語 (署名の後ろ) が 0 なら 1 にして初期化の関数を呼び、終われば 2 にする。他のスレッドが呼んでいる
/// 間は実行を譲って待つ。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn once(code: &mut Vec<u8>) {
    code.extend_from_slice(&[
        0x31, 0xC0, // 繰り返し: xor eax, eax
        0xB9, 0x01, 0x00, 0x00, 0x00, // mov ecx, 1
        0xF0, 0x0F, 0xB1, 0x4F, 0x08, // lock cmpxchg [rdi+8], ecx
        0x74, 0x0E, // je 呼ぶ
        0x83, 0xF8, 0x02, // cmp eax, 2
        0x74, 0x14, // je 終わり
    ]);
    host(code, Function::ThreadYield);
    // jmp 繰り返し
    code.extend_from_slice(&[0xEB, 0xE4]);
    // 呼ぶ: push rdi ; call rsi ; pop rdi ; mov dword [rdi+8], 2 ; 終わり: xor eax, eax ; ret
    code.extend_from_slice(&[0x57, 0xFF, 0xD6, 0x5F, 0xC7, 0x47, 0x08, 0x02, 0x00, 0x00, 0x00, 0x31, 0xC0, 0xC3]);
}

/// `pthread_create` と、作ったスレッドの始まり (RDI が引数、RSI が始めの関数、RSP は 16 の倍数): 関数の戻り値を RBX に持ち、
/// 後始末の関数を呼び切ってから終わる。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn create(code: &mut Vec<u8>) {
    // lea r8, [rip + 始まり] ; mov r10, rcx
    code.extend_from_slice(&[0x4C, 0x8D, 0x05, 0x0B, 0x00, 0x00, 0x00, 0x49, 0x89, 0xCA]);
    host(code, Function::ThreadCreate);
    code.push(0xC3);
    // 始まり: call rsi ; mov rbx, rax
    code.extend_from_slice(&[0xFF, 0xD6, 0x48, 0x89, 0xC3]);
    // スレッドごとの変数の後始末、鍵の後始末の順 (関数は RAX、値は RDI)
    until_none(code, Function::NextTlvHandler);
    until_none(code, Function::ThreadDestructor);
    // mov rdi, rbx
    code.extend_from_slice(&[0x48, 0x89, 0xDF]);
    host(code, Function::ThreadOver);
    code.extend_from_slice(&[0x0F, 0x0B]);
}

/// `__tlv_bootstrap`: RDI の指す記述子の変数の番地を RAX に返す。他のレジスタは変えない (システムコールが壊す
/// RCX と R11 は積んで戻す)。
#[flux_rs::spec(fn(&mut Vec<u8>))]
pub(super) fn variable(code: &mut Vec<u8>) {
    // push rcx ; push r11
    code.extend_from_slice(&[0x51, 0x41, 0x53]);
    host(code, Function::TlvAddress);
    // pop r11 ; pop rcx ; ret
    code.extend_from_slice(&[0x41, 0x5B, 0x59, 0xC3]);
}
