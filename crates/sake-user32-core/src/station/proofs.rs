//! デスクトップとウィンドウステーションの名前の答え方の検査。Windows 実機との照合は guest/deskname.c の縦断試験。

use super::{NAME, Named, TYPE, sized};
use sake_kernel32_core::encoding::Encoding;

/// 名前と種類だけに答え、どれも終わりの 0 を含めて 14 文字に収まる ASCII。
#[kani::proof]
#[kani::unwind(1)]
fn user_object_texts() {
    let index: u32 = kani::any();
    let named = if kani::any() { Named::Desktop } else { Named::Station };
    match named.text(index) {
        Some(text) => {
            assert!(index == NAME || index == TYPE);
            assert!(text.len() < 14);
            let at: usize = kani::any();
            kani::assume(at < text.len());
            assert!(matches!(text.as_bytes()[at], 1..=0x7F));
        }
        None => assert!(index != NAME && index != TYPE),
    }
}

/// 入る大きさはその幅の文字列の大きさから、足りないときの大きさは幅に依らず UTF-16 のもの。
#[kani::proof]
#[kani::unwind(1)]
fn user_object_sizes() {
    let len: u32 = kani::any();
    kani::assume(len < 1 << 30);
    let length: u32 = kani::any();
    let encoding = if kani::any() { Encoding::Ansi } else { Encoding::Wide };
    let own = if encoding == Encoding::Ansi { len + 1 } else { 2 * len + 2 };
    match sized(len, encoding, length) {
        Ok(size) => assert!(length >= size && size == own),
        Err(size) => assert!(length < own && size == 2 * len + 2),
    }
}
