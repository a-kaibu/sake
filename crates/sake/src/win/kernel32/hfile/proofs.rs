//! 開き方の全ての値の証明 (`open_mode`)。

use super::{FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ, GENERIC_WRITE, open_mode};

/// 全ての開き方で、権利は下の 2 ビット、共有は 0x70 のビットだけで決まり、権利は空にならず、消す共有を許さない。
#[kani::proof]
#[kani::unwind(1)]
fn hfile_open_modes() {
    let mode: u32 = kani::any();
    let (access, share) = open_mode(mode);
    assert_eq!((access, share), open_mode(mode & 0x73));
    assert_eq!(access & GENERIC_READ != 0, mode & 3 != 1);
    assert_eq!(access & GENERIC_WRITE != 0, mode & 3 != 0);
    assert_eq!(access & !(GENERIC_READ | GENERIC_WRITE), 0);
    assert_eq!(share & !(FILE_SHARE_READ | FILE_SHARE_WRITE), 0);
    let kind = mode >> 4 & 7;
    assert_eq!(share & FILE_SHARE_READ != 0, kind != 1 && kind != 3);
    assert_eq!(share & FILE_SHARE_WRITE != 0, kind != 1 && kind != 2);
}
