//! 呼び口の機械語の中の、短い飛び先と、ブロックに順に渡す繰り返し。

use crate::objc::library::Code;

/// 前へ飛ぶ短い飛び先。`opcode` を置き、返した所を [`land`] に渡す。
pub(super) fn ahead(code: &mut Code, opcode: u8) -> usize {
    code.put(&[opcode, 0]);
    code.bytes.len()
}

/// [`ahead`] の飛び先を、ここにする。
pub(super) fn land(code: &mut Code, from: usize) {
    let distance = code.bytes.len().checked_sub(from).and_then(|distance| i8::try_from(distance).ok());
    if let (Some(distance), Some(at)) = (distance, from.checked_sub(1).and_then(|at| code.bytes.get_mut(at))) {
        [*at] = distance.to_le_bytes();
    }
}

/// `to` (ここより前の長さ) へ戻る。
pub(super) fn back(code: &mut Code, to: usize) {
    let distance = code.bytes.len().checked_add(2).and_then(|after| after.checked_sub(to)).and_then(|distance| i8::try_from(distance).ok()).and_then(i8::checked_neg);
    // (収まらない距離は書けないので、そこで止まる命令にする)
    match distance {
        Some(distance) => {
            let [byte] = distance.to_le_bytes();
            code.put(&[0xEB, byte]);
        }
        None => code.put(&[0x0F, 0x0B]),
    }
}

/// ブロックに順に渡すメソッドの本体。`element` は R13 番目の物を RAX に置き (RBX は受け手)、無ければ抜ける飛び先を返す。
/// `pass` は RAX の物と後の引数を置く。ブロックは R12、`stop` は `[rsp]`。
pub(super) fn walking(code: &mut Code, element: impl FnOnce(&mut Code) -> usize, pass: &[u8]) {
    // push rbx ; push r12 ; push r13 ; sub rsp, 16 ; mov rbx, rdi ; mov r12, rdx ; xor r13d, r13d ; mov byte [rsp], 0
    code.put(&[0x53, 0x41, 0x54, 0x41, 0x55, 0x48, 0x83, 0xEC, 0x10, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4, 0x45, 0x31, 0xED, 0xC6, 0x04, 0x24, 0x00]);
    let next = code.bytes.len();
    let end = element(code);
    // mov rsi, rax ; mov rdi, r12 ; 後の引数
    code.put(&[0x48, 0x89, 0xC6, 0x4C, 0x89, 0xE7]);
    code.put(pass);
    // call [r12+16] ; cmp byte [rsp], 0 ; jne 終わり ; inc r13
    code.put(&[0x41, 0xFF, 0x54, 0x24, 0x10, 0x80, 0x3C, 0x24, 0x00]);
    let stopped = ahead(code, 0x75);
    code.put(&[0x49, 0xFF, 0xC5]);
    back(code, next);
    land(code, end);
    land(code, stopped);
    // add rsp, 16 ; pop r13 ; pop r12 ; pop rbx ; ret
    code.put(&[0x48, 0x83, 0xC4, 0x10, 0x41, 0x5D, 0x41, 0x5C, 0x5B, 0xC3]);
}
