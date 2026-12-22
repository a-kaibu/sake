//! IsBadWritePtr の範囲の Kani の検証。

use super::{Span, span};

/// 任意の番地と大きさで、大きさ 0 は空、NULL と 32 ビットの終わりを越えるものは書けない、他は触って確かめる。
#[kani::proof]
#[kani::unwind(1)]
fn bad_pointer_span() {
    let address: u32 = kani::any();
    let size: u32 = kani::any();
    let end = u64::from(address) + u64::from(size);
    let expected = match (size, address) {
        (0, _) => Span::Empty,
        (_, 0) => Span::Bad,
        (_, _) if end > 0x1_0000_0000 => Span::Bad,
        (_, _) => Span::Touch,
    };
    assert_eq!(span(address, size), expected);
}
