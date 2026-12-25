//! 一覧の行の文字の旗の証明。

use super::{CALCULATE, HIDE_PREFIX, NO_PREFIX, ROW, style_of};

/// どの旗でも、測った組だけが読め、読み方は旗のビットと合う。
#[kani::proof]
#[kani::unwind(1)]
fn user_row_style() {
    let flags: u32 = kani::any();
    let extra = flags & (CALCULATE | NO_PREFIX | HIDE_PREFIX);
    match style_of(flags) {
        None => assert!(flags != ROW | extra),
        Some(style) => {
            assert!(flags == ROW | extra);
            assert!(style.calculate == (flags & CALCULATE != 0));
            assert!(style.marks == (flags & NO_PREFIX == 0));
            assert!(style.underlined == (flags & (NO_PREFIX | HIDE_PREFIX) == 0));
        }
    }
}
