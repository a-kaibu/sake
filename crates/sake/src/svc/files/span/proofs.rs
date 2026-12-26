//! 範囲のぶつかりの性質。Windows 実機との照合は guest/filelock.c の縦断試験。

use super::Span;

/// 範囲の終わり (128 ビットで、あふれない)。
fn end(span: Span) -> u128 {
    u128::from(span.start) + u128::from(span.len)
}

/// 範囲を作れるのは終わりが 2 の 64 乗までのときだけで、ぶつかりは互いの始まりが相手の終わりより前のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn file_span_collisions() {
    let (start, len): (u64, u64) = (kani::any(), kani::any());
    let limit = 1u128 << 64;
    let made = Span::new(sake_geom::Span { start, len });
    assert_eq!(made.is_some(), u128::from(start) + u128::from(len) <= limit);
    let cut = Span::within(sake_geom::Span { start, len });
    assert_eq!((cut.start, end(cut)), (start, (u128::from(start) + u128::from(len)).min(limit)));
    let other = Span::new(sake_geom::Span { start: kani::any(), len: kani::any() });
    if let (Some(a), Some(b)) = (made, other) {
        assert_eq!(a, cut);
        assert_eq!(a.collides(b), u128::from(a.start) < end(b) && u128::from(b.start) < end(a));
        assert_eq!(a.collides(b), b.collides(a));
    }
}
