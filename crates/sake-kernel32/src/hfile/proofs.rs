//! 開き方の全ての値の証明 と、作る属性・閉じた答えの証明 (`open_mode`・`created_attributes`・`closed`)。

use super::{FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ, GENERIC_WRITE, closed, created_attributes, open_mode};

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

/// 閉じたときだけ 0。
#[kani::proof]
#[kani::unwind(1)]
fn hfile_closed() {
    let answer: u32 = kani::any();
    assert_eq!(closed(answer) == 0, answer != 0);
    assert_eq!(closed(answer) == u32::MAX, answer == 0);
}
