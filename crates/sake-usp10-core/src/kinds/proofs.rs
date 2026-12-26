//! 改行の種類の表の証明。

use super::{KINDS, attribute};

/// 表の種類の全ての組に答えがあり、表に無い種類だけを断り、SCRIPT_LOGATTR の持つ五つのビットだけを使うこと。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_break_attributes() {
    let line: usize = kani::any();
    let before: Option<usize> = kani::any();
    let found = attribute(before, line);
    assert_eq!(found.is_some(), line < KINDS && before.is_none_or(|before| before < KINDS));
    if let Some(bits) = found {
        assert_eq!(bits & 0xE0, 0);
    }
}
