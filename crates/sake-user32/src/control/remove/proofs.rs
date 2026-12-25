//! 見えないダイアログの中のコントロールをメッセージなしで壊せる形 (`quiet_removal`) の性質。Windows 実機との照合は
//! guest/richedit.c の縦断試験。

use super::{WS_EX_NOPARENTNOTIFY, quiet_removal};

/// 壊せるのは、生きていて子の無い WS_EX_NOPARENTNOTIFY のコントロールだけ。他の拡張の様式のビットは関わらない。
#[kani::proof]
#[kani::unwind(1)]
fn control_removal_rule() {
    let alive: bool = kani::any();
    let childless: bool = kani::any();
    let ex_style: u32 = kani::any();
    let removable = quiet_removal(alive, childless, ex_style);
    assert_eq!(removable, alive && childless && ex_style & WS_EX_NOPARENTNOTIFY != 0);
    assert_eq!(removable, quiet_removal(alive, childless, ex_style | !WS_EX_NOPARENTNOTIFY) && ex_style & WS_EX_NOPARENTNOTIFY != 0);
}
