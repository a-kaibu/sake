//! ヒープの容量の決め方と、一番長い空きの性質。

use super::{Align, Block, largest};

/// 容量は、揃えの倍数で、要求 (0 は 1 として) 以上の最も小さいもの。32 ビットに収まらなければ無い。
#[kani::proof]
#[kani::unwind(1)]
fn heap_block_capacity() {
    let size: u32 = kani::any();
    let align = if kani::any() { Align::Eight } else { Align::Sixteen };
    let unit = align.bytes();
    match Block::new(size, align) {
        Some(block) => {
            let bytes = block.capacity();
            assert!(block.size() == size);
            assert!(bytes % unit == 0 && bytes >= size.max(1) && bytes - size.max(1) < unit);
        }
        None => assert!(size > u32::MAX - (unit - 1)),
    }
}

/// 答えは空いた範囲と残りのどれよりも短くなく、そのどれかに等しい。
#[kani::proof]
#[kani::unwind(6)]
fn heap_largest_free() {
    let (free, rest): ([u32; 4], u32) = (kani::any(), kani::any());
    let longest = largest(free.into_iter(), rest);
    assert!(longest >= rest && free.iter().all(|len| longest >= *len));
    assert!(longest == rest || free.contains(&longest));
}
