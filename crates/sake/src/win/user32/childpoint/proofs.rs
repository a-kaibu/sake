//! 点の下の子の、旗で子を飛ばす規則の証明。子の並びの探索と Windows 実機との照合は guest/winpoint.c の縦断試験。

use super::skipped;

/// 三つの旗はそれぞれ自分の様式だけを見て、旗を足して飛ばさなくなる子は無い。任意の旗と様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_point_skips() {
    let (flags, more, style, ex_style): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let visible: bool = kani::any();
    assert!(!skipped(0, visible, style, ex_style));
    assert!(!skipped(flags & !7, visible, style, ex_style));
    assert_eq!(skipped(1, visible, style, ex_style), !visible);
    assert_eq!(skipped(2, visible, style, ex_style), style & 0x0800_0000 != 0);
    assert_eq!(skipped(4, visible, style, ex_style), ex_style & 0x20 != 0);
    let each = (flags & 1 != 0 && skipped(1, visible, style, ex_style)) || (flags & 2 != 0 && skipped(2, visible, style, ex_style)) || (flags & 4 != 0 && skipped(4, visible, style, ex_style));
    assert_eq!(skipped(flags, visible, style, ex_style), each);
    if skipped(flags, visible, style, ex_style) {
        assert!(skipped(flags | more, visible, style, ex_style));
    }
}
