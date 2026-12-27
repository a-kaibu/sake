//! 一行の形の性質の試験。

use proptest::prelude::*;

use super::Line;
use crate::calendar;

proptest! {
    /// 行は日時で始まり、名前と番号の後に文字があり、改行一つで終わる。
    #[test]
    fn a_written_line_ends_with_one_newline(seconds in 0_i64..4_000_000_000, millis in 0_u32..1000, process: u32, thread: u64, message in "[a-z ]{0,20}", ends: bool) {
        let time = calendar::broken_down(seconds).ok_or_else(|| TestCaseError::fail("year"))?;
        let message = if ends { format!("{message}\n") } else { message };
        let line = Line { time, millis, program: b"app", process, thread, message: message.as_bytes() }.written();
        let tail = format!(" app[{process}:{thread}] {}\n", message.trim_end_matches('\n'));
        prop_assert!(line.ends_with(tail.as_bytes()));
        // 日時は 23 文字
        prop_assert_eq!(line.len().checked_sub(tail.len()), Some(23));
    }
}

#[test]
fn the_line_reads_as_recorded() {
    let time = calendar::broken_down(0).expect("1970");
    let line = Line { time, millis: 7, program: b"appkit-mainmenu", process: 4321, thread: 98765, message: b"MainMenu/File/New" }.written();
    assert_eq!(line, b"1970-01-01 00:00:00.007 appkit-mainmenu[4321:98765] MainMenu/File/New\n");
}
