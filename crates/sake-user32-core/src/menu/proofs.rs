//! メニューのハンドル (`minted`) の性質。

use super::handle::minted;

/// 新しいハンドル (型のとおり 0 にならない) の次に返すハンドルは必ず前のものより大きい (控えが 0 に戻って初めから返し直すこともない)。
#[kani::proof]
#[kani::unwind(1)]
fn menu_handles_never_repeat() {
    let Some((handle, next)) = minted(kani::any()) else { return };
    assert!(next > handle.get());
    if let Some((following, _)) = minted(next) {
        assert!(following > handle);
    }
}
