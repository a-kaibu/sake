//! 待つスレッドの列の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::woken_count;

/// 起こす数は列の長さを越えず、列が空でなければ 0 にならない。錠の起こし方は、先頭が排他なら一つ、共有なら続く共有の全て。
#[kani::proof]
#[kani::unwind(1)]
fn park_wake_counts() {
    let (how, shared, len): (u32, usize, usize) = (kani::any(), kani::any(), kani::any());
    kani::assume(shared <= len);
    let count = woken_count(how, shared, len);
    assert_eq!(count.is_some(), how <= 2);
    if let Some(count) = count {
        assert!(count <= len && (count > 0 || len == 0));
        let wanted = match how {
            0 => 1,
            1 => len,
            _ if shared > 0 => shared,
            _ => 1,
        };
        assert!(len == 0 || count == wanted);
    }
}
