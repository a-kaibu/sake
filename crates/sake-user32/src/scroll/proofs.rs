//! スクロールバーを置く呼び出しを受けるウィンドウの Kani の検証。

use super::shown_unchanged;
use crate::frame::{WS_HSCROLL, WS_VSCROLL};

/// 見えるウィンドウで測った形は、前にも後にもバーの無いもの。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_shown() {
    let (before, after): (u32, u32) = (kani::any(), kani::any());
    let bare = |style: u32| style & WS_VSCROLL == 0 && style & WS_HSCROLL == 0;
    assert!(shown_unchanged(before, after) == (bare(before) && bare(after)));
}
