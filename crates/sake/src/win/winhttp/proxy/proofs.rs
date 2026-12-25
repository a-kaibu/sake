//! WINHTTP_CURRENT_USER_IE_PROXY_CONFIG の並びの性質。Windows 実機との照合は guest/netmisc.c の縦断試験。

use super::layout;

/// 四つの語は 4 バイトずつ、順のままリトルエンディアンで並ぶ。
#[kani::proof]
#[kani::unwind(5)]
fn winhttp_config_bytes() {
    let words: [u32; 4] = kani::any();
    let bytes = layout(words);
    let (chunks, rest) = bytes.as_chunks::<4>();
    assert!(rest.is_empty() && chunks.len() == 4);
    let at: usize = kani::any();
    kani::assume(at < 4);
    assert!(u32::from_le_bytes(chunks[at]) == words[at]);
}
