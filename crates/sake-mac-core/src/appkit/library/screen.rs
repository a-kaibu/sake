//! `NSScreen` のメソッドの表、`NSArray` の `enumerateObjectsUsingBlock:`、画面を覆う CoreGraphics の関数。

use super::{Assembly, Method, Methods, methods};
use crate::appkit::screen::{NOTHING_CAPTURED, SHIELDING};

/// CoreGraphics のインストール名。その関数は AppKit の頁にある。
pub const COREGRAPHICS: &[u8] = b"/System/Library/Frameworks/CoreGraphics.framework/Versions/A/CoreGraphics";

/// `NSScreen` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMethod {
    /// `+screens`
    Screens,
    /// `+mainScreen`
    Main,
    /// `-frame`
    Frame,
    /// `-visibleFrame`
    Visible,
    /// `-backingScaleFactor`
    Scale,
}

/// インスタンスメソッドと、クラスメソッドの表。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 2] {
    let mut ask = |method| assembly.ask(Method::Screen(method));
    [
        methods([(b"frame", ask(ScreenMethod::Frame)), (b"visibleFrame", ask(ScreenMethod::Visible)), (b"backingScaleFactor", ask(ScreenMethod::Scale))]),
        methods([(b"screens", ask(ScreenMethod::Screens)), (b"mainScreen", ask(ScreenMethod::Main))]),
    ]
}

/// `-[NSArray enumerateObjectsUsingBlock:]`。`count` と `object_at` は同じ配列の呼び口。ブロックが `*stop` に 0 でない値を
/// 書けば、そこで終わる。
pub(super) fn enumerate(assembly: &mut Assembly, count: u64, object_at: u64) -> u64 {
    let at = assembly.code.begin();
    // push rbx ; push r12 ; push r13 ; sub rsp, 16 ; mov rbx, rdi ; mov r12, rdx ; xor r13d, r13d ; mov byte [rsp], 0
    assembly.code.put(&[0x53, 0x41, 0x54, 0x41, 0x55, 0x48, 0x83, 0xEC, 0x10, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4, 0x45, 0x31, 0xED, 0xC6, 0x04, 0x24, 0x00]);
    // 次: mov rdi, rbx ; call count ; cmp r13, rax ; jae 終わり
    assembly.code.put(&[0x48, 0x89, 0xDF]);
    assembly.code.call(count);
    assembly.code.put(&[0x49, 0x39, 0xC5, 0x73, 0x2F]);
    // mov rdi, rbx ; mov rdx, r13 ; call object_at
    assembly.code.put(&[0x48, 0x89, 0xDF, 0x4C, 0x89, 0xEA]);
    assembly.code.call(object_at);
    // mov rsi, rax ; mov rdi, r12 ; mov rdx, r13 ; mov rcx, rsp ; call [r12+16] ; cmp byte [rsp], 0 ; jne 終わり ; inc r13 ; jmp 次
    assembly.code.put(&[0x48, 0x89, 0xC6, 0x4C, 0x89, 0xE7, 0x4C, 0x89, 0xEA, 0x48, 0x89, 0xE1, 0x41, 0xFF, 0x54, 0x24, 0x10, 0x80, 0x3C, 0x24, 0x00, 0x75, 0x05, 0x49, 0xFF, 0xC5, 0xEB, 0xBC]);
    // 終わり: add rsp, 16 ; pop r13 ; pop r12 ; pop rbx ; ret
    assembly.code.put(&[0x48, 0x83, 0xC4, 0x10, 0x41, 0x5D, 0x41, 0x5C, 0x5B, 0xC3]);
    at
}

/// CoreGraphics の関数の名前と番地。
pub(super) fn functions(assembly: &mut Assembly) -> [(&'static [u8], u64); 2] {
    let mut answering = |value: u32| {
        let at = assembly.code.begin();
        // mov eax, value ; ret
        assembly.code.put(&[0xB8]);
        assembly.code.put(&value.to_le_bytes());
        assembly.code.put(&[0xC3]);
        at
    };
    [(b"_CGShieldingWindowLevel", answering(SHIELDING)), (b"_CGReleaseAllDisplays", answering(NOTHING_CAPTURED))]
}
