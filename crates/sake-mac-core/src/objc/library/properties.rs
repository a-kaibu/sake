//! `objc_getProperty` と `objc_setProperty` (objc4 の `objc-accessors.mm`)。参照の数を変えるメッセージを送る形だけなので、
//! 機械語にする。

use super::Code;

/// 参照の数と写しのメッセージを送る関数の番地。
#[derive(Clone, Copy)]
pub(super) struct Sends {
    pub(super) retain: u64,
    pub(super) release: u64,
    pub(super) autorelease: u64,
    pub(super) copy: u64,
    pub(super) mutable_copy: u64,
}

/// `objc_getProperty(self, _cmd, offset, atomic)`: 変数の値。atomic なら retain して autorelease したもの。
fn get(code: &mut Code, sends: Sends) -> u64 {
    let at = code.begin();
    // mov rax, [rdi + rdx] ; test cl, cl ; jz 戻る ; push rbx ; mov rdi, rax ; call retain
    code.put(&[0x48, 0x8B, 0x04, 0x17, 0x84, 0xC9, 0x74, 0x12, 0x53, 0x48, 0x89, 0xC7]);
    code.relative(0xE8, sends.retain);
    // mov rdi, rax ; pop rbx ; jmp autorelease
    code.put(&[0x48, 0x89, 0xC7, 0x5B]);
    code.relative(0xE9, sends.autorelease);
    code.put(&[0xC3]);
    at
}

/// `objc_setProperty(self, _cmd, offset, value, atomic, copy)`: 新しい値 (`copy` が 0 なら retain、2 なら
/// `mutableCopyWithZone:`、他は `copyWithZone:` の答え) を変数に書き、前の値を release する。
fn set(code: &mut Code, sends: Sends) -> u64 {
    let at = code.begin();
    // push rbx ; lea rbx, [rdi + rdx] ; mov rdi, rcx ; xor edx, edx (zone は nil) ; cmp r9b, 2 ; je 可変の写し
    // test r9b, r9b ; je retain
    code.put(&[0x53, 0x48, 0x8D, 0x1C, 0x17, 0x48, 0x89, 0xCF, 0x31, 0xD2, 0x41, 0x80, 0xF9, 0x02, 0x74, 0x0C, 0x45, 0x84, 0xC9, 0x74, 0x0E]);
    code.relative(0xE8, sends.copy);
    // jmp 書く
    code.put(&[0xEB, 0x0C]);
    code.relative(0xE8, sends.mutable_copy);
    code.put(&[0xEB, 0x05]);
    code.relative(0xE8, sends.retain);
    // mov rdi, [rbx] ; mov [rbx], rax ; pop rbx ; jmp release
    code.put(&[0x48, 0x8B, 0x3B, 0x48, 0x89, 0x03, 0x5B]);
    code.relative(0xE9, sends.release);
    at
}

/// 呼び口を置いて、名前と番地を返す。
pub(super) fn functions(code: &mut Code, sends: Sends) -> [(&'static [u8], u64); 2] {
    [(b"_objc_getProperty", get(code, sends)), (b"_objc_setProperty", set(code, sends))]
}
