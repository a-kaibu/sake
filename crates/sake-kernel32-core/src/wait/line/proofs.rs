//! 待つスレッドの列の起こす数の性質。

use super::Wake;

/// 起こす数は列の長さを越えず、列が空でなければ 0 にならない。錠の起こし方は、先頭が排他なら一つ、共有なら続く共有の全て。
#[kani::proof]
#[kani::unwind(1)]
fn park_wake_counts() {
    let (how, shared, len): (u32, usize, usize) = (kani::any(), kani::any(), kani::any());
    kani::assume(shared <= len);
    let wake = Wake::named(how);
    assert_eq!(wake.is_some(), how <= 2);
    if let Some(wake) = wake {
        let count = wake.count(shared, len);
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
