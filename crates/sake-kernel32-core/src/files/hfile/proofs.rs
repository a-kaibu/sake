//! 開き方と作る属性の全ての値の証明 (`open_mode`・`created_attributes`)。

use super::{GENERIC_READ, GENERIC_WRITE, SHARE_READ, SHARE_WRITE, created_attributes, open_mode};

/// 全ての開き方で、権利は下の 2 ビット、共有は 0x70 のビットだけで決まり、権利は空にならず、消す共有を許さない。
#[kani::proof]
#[kani::unwind(1)]
fn hfile_open_modes() {
    let mode: u32 = kani::any();
    let opening = open_mode(mode);
    assert_eq!(opening, open_mode(mode & 0x73));
    assert_eq!(opening.access & GENERIC_READ != 0, mode & 3 != 1);
    assert_eq!(opening.access & GENERIC_WRITE != 0, mode & 3 != 0);
    assert_eq!(opening.access & !(GENERIC_READ | GENERIC_WRITE), 0);
    assert_eq!(opening.share & !(SHARE_READ | SHARE_WRITE), 0);
    let kind = mode >> 4 & 7;
    assert_eq!(opening.share & SHARE_READ != 0, kind != 1 && kind != 3);
    assert_eq!(opening.share & SHARE_WRITE != 0, kind != 1 && kind != 2);
}

/// 全ての属性で、受け取るのは測ったビットだけで、落とすのはラベルのビットだけ。
#[kani::proof]
#[kani::unwind(1)]
fn hfile_created_attributes() {
    let attributes: u32 = kani::any();
    let answer = created_attributes(attributes);
    assert_eq!(answer.is_some(), attributes & !0x1BF == 0);
    if let Some(passed) = answer {
        assert_eq!(passed & 8, 0);
        assert_eq!(passed | attributes & 8, attributes);
    }
}
