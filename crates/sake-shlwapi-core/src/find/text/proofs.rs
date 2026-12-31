//! 字に分けた列の長さと位置の性質。

use sake_winapi::encoding::Encoding;
use super::{Extent, Piece, units_of};

/// 字の列の長さは、終わりの字の初めと幅の和。
#[kani::proof]
#[kani::unwind(3)]
fn find_window_lengths() {
    let at: usize = kani::any();
    kani::assume(at < 0x1_0000);
    let pair: bool = kani::any();
    let piece = Piece { at, code: kani::any(), unit: kani::any(), head: kani::any(), pair };
    assert!(piece.width() == if pair { 2 } else { 1 });
    assert!(units_of(&[piece]) == at + piece.width());
    assert!(units_of(&[]) == 0);
}

/// 終わりの位置は、文字列の中の単位の境のアドレスのときだけあり、その位置のアドレスは終わりの引数に戻る。
#[kani::proof]
#[kani::unwind(2)]
fn find_last_offsets() {
    let (text, last): (u32, u32) = (kani::any(), kani::any());
    let len: usize = kani::any_where(|&len: &usize| len <= 0x1000_0000);
    let wide: bool = kani::any();
    if let Some(at) = (Extent { text, family: if wide { Encoding::Wide } else { Encoding::Ansi }, len }).offset(last) {
        assert!(at <= len);
        let bytes = if wide { at * 2 } else { at };
        assert!(u64::from(text) + bytes as u64 == u64::from(last));
    } else {
        assert!(last < text || (wide && (last - text) % 2 == 1) || (last - text) as usize / if wide { 2 } else { 1 } > len);
    }
}
