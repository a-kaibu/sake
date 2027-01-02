//! 流れのソケットの塊一つの実の大きさ (Linux の `skb->truesize`)。
//!
//! 本物の Linux (x86-64) は、内容の先の 3776 バイトまでを塊の頭に、残りをページに置く。頭は内容と後ろの `skb_shared_info` の
//! 320 バイトを `kmalloc` の区分の大きさで取り、`sk_buff` の 256 バイトが加わる。ページはページの大きさの倍数で数える。

use sake_num::{Absent, OrAbsent as _};

/// 塊の頭に置ける内容の上限 (`SKB_MAX_HEAD(0)`)。
const HEAD: usize = 3776;
/// 頭の後ろの `skb_shared_info`。
const SHARED: usize = 320;
/// `sk_buff` そのもの。
const ITSELF: usize = 256;
/// ページの大きさ。
const PAGE: usize = 4096;

/// `len` バイトの塊の実の大きさ。`len` は [`super::CHUNK`] 以下。
///
/// # 契約
/// - 後: 頭の区分と `sk_buff` と、残りのページ @test(sake-net-core local::pair::tests::writes_stop_where_linux_stops)
///   内容より大きく、長さが増えても減らない @test(sake-net-core local::pair::truesize::tests::a_chunk_is_charged_more_than_it_holds)
#[must_use]
pub fn truesize(len: usize) -> usize {
    let over = len.saturating_sub(HEAD);
    // (残りをページに置くとき、頭に残るのは、内容からページの丸めを引いた分)
    let paged = len.min(over.next_multiple_of(PAGE));
    let head = len.saturating_sub(paged).saturating_add(SHARED).checked_next_power_of_two().absent(Absent::OutOfRange, usize::MAX).max(512);
    head.saturating_add(ITSELF).saturating_add(paged.next_multiple_of(PAGE))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_chunk_is_charged_more_than_it_holds(len in 0usize..36_545) {
            let charged = truesize(len);
            prop_assert!(charged >= len.saturating_add(SHARED).saturating_add(ITSELF));
            prop_assert!(truesize(len.saturating_add(1)) >= charged);
        }
    }
}
