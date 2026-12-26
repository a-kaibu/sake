//! 流れの語の性質。Windows 実機との照合は guest/wicstream.c。

use super::super::stream::joined;

/// 全ての 2 語で: 64 ビットの値は下の語と上の語を並べたもの。
#[kani::proof]
fn wic_stream_words_are_joined() {
    let (low, high): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(joined(low, high), u64::from(low) | u64::from(high) << 32);
}
