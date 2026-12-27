//! `_Block_object_assign` と `_Block_object_dispose` (libSystem の名前で取り込まれる)。取り込んだ物がオブジェクトの
//! ブロックだけで、ほかの取り込み (ブロックや `__block` の変数) は測っていないので止まる。

use super::{Call, Code};

/// 旗の `BLOCK_FIELD_IS_OBJECT`。
const OBJECT: u8 = 3;

/// `code` に二つの関数を置き、名前と番地を返す。`retain` と `release` は同じ頁の関数。
pub(super) fn assembled(code: &mut Code, retain: u64, release: u64) -> [(&'static [u8], u64); 2] {
    let other = code.ask(Call::BlockField);
    // _Block_object_assign(場所, 物, 旗): cmp edx, 3 ; jne other ; mov [rdi], rsi ; mov rdi, rsi ; jmp retain
    let assign = code.begin();
    code.put(&[0x83, 0xFA, OBJECT, 0x0F]);
    code.relative(0x85, other);
    code.put(&[0x48, 0x89, 0x37, 0x48, 0x89, 0xF7]);
    code.relative(0xE9, retain);
    // _Block_object_dispose(物, 旗): cmp esi, 3 ; jne other ; jmp release
    let dispose = code.begin();
    code.put(&[0x83, 0xFE, OBJECT, 0x0F]);
    code.relative(0x85, other);
    code.relative(0xE9, release);
    [(b"__Block_object_assign", assign), (b"__Block_object_dispose", dispose)]
}
