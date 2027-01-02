//! 始める前に `+load` を呼んでから実行ファイルの入口へ移る機械語と、その表。RBX が表を指して始まる。

use super::code::Code;
use crate::objc::image::Loading;

/// `+load` のセレクタの名前 (終わりの 0 つき)。
const SELECTOR: &[u8] = b"load\0";
/// 表の一つの呼び出し (クラス、セレクタ、実装) の大きさ。
const ROW: usize = 24;
/// 呼び出しの後ろに置く、終わりの 0 と入口の番地の大きさ。
const TAIL: usize = 16;

/// 表の番地と、呼んだ後に移る入口の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Startup {
    /// 表を置く番地。
    pub table: u64,
    /// 実行ファイルの入口。
    pub entry: u64,
}

/// `at.table` に置く表: 呼び出しごとのクラスとセレクタと実装、終わりの 0、入口、セレクタの名前。
#[must_use]
pub fn startup_table(at: Startup, calls: &[Loading]) -> Vec<u8> {
    let name = at.table.wrapping_add(sake_num::len64(calls.len().saturating_mul(ROW).saturating_add(TAIL)));
    let mut table = Vec::new();
    for call in calls {
        for word in [call.class, name, call.imp] {
            table.extend_from_slice(&word.to_le_bytes());
        }
    }
    for word in [0, at.entry] {
        table.extend_from_slice(&word.to_le_bytes());
    }
    table.extend_from_slice(SELECTOR);
    table
}

/// 呼び口を置いて番地を返す。`main` の引数と RSP を、呼び出し先が保つレジスタに逃がしてから呼ぶ。
pub(super) fn loader(code: &mut Code) -> u64 {
    let at = code.begin();
    // mov r13, rdi ; mov r14, rsi ; mov r15, rdx ; mov r12, rcx ; mov rbp, rsp ; and rsp, -16
    code.put(&[0x49, 0x89, 0xFD, 0x49, 0x89, 0xF6, 0x49, 0x89, 0xD7, 0x49, 0x89, 0xCC, 0x48, 0x89, 0xE5, 0x48, 0x83, 0xE4, 0xF0]);
    // 次: mov rdi, [rbx] ; test rdi, rdi ; jz 終わり ; mov rsi, [rbx+8] ; call [rbx+16] ; add rbx, 24 ; jmp 次
    code.put(&[0x48, 0x8B, 0x3B, 0x48, 0x85, 0xFF, 0x74, 0x0D, 0x48, 0x8B, 0x73, 0x08, 0xFF, 0x53, 0x10, 0x48, 0x83, 0xC3, 0x18, 0xEB, 0xEB]);
    // 終わり: mov rsp, rbp ; mov rdi, r13 ; mov rsi, r14 ; mov rdx, r15 ; mov rcx, r12 ; jmp [rbx+8]
    code.put(&[0x48, 0x89, 0xEC, 0x4C, 0x89, 0xEF, 0x4C, 0x89, 0xF6, 0x4C, 0x89, 0xFA, 0x4C, 0x89, 0xE1, 0xFF, 0x63, 0x08]);
    at
}

#[cfg(test)]
mod tests;
