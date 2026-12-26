use super::{Layout, Lines, Scanned, Span};
use crate::incoming::fake::Fake;
use proptest::prelude::*;

/// 画素が 54 から始まる、4 行で行の間が 16、行が 15 バイトの絵の `span` を読み、呼び順、終わり方、読んだ行の数を返す。
fn run(upward: bool, span: Span, fail: u32, short: u32) -> (String, Scanned, usize) {
    let data = vec![7; 54 + 64];
    let layout = Layout { first: 54, height: 4, upward, stride: 16, row: 15 };
    let (mut lines, mut ask) = Lines::new(layout, span);
    let (mut stream, mut calls) = (Fake::new(&data), 0_u32);
    loop {
        calls = calls.saturating_add(1);
        let mut answer = stream.answer(&ask);
        if calls == short {
            answer.bytes.pop();
        }
        if calls == fail {
            answer.result = 0x8004_1234;
        }
        match lines.step(&answer) {
            Scanned::Ask(next) => ask = next,
            done @ (Scanned::Done | Scanned::Failed(_) | Scanned::Unmeasured) => return (stream.trace(), done, lines.rows().len()),
        }
    }
}

#[test]
fn rows_are_read_from_the_top_of_the_rectangle() {
    let whole = Span { top: 0, count: 4 };
    assert_eq!(run(true, whole, 0, 0), ("s0:102 r15 s0:86 r15 s0:70 r15 s0:54 r15".to_owned(), Scanned::Done, 4));
    assert_eq!(run(false, whole, 0, 0).0, "s0:54 r15 s0:70 r15 s0:86 r15 s0:102 r15");
    assert_eq!(run(true, Span { top: 1, count: 2 }, 0, 0).0, "s0:86 r15 s0:70 r15");
}

#[test]
fn failures_keep_the_rows_read() {
    let whole = Span { top: 0, count: 4 };
    assert_eq!(run(true, whole, 3, 0), ("s0:102 r15 s0:86".to_owned(), Scanned::Failed(0x8004_1234), 1));
    assert_eq!(run(true, whole, 2, 0).2, 0);
    assert_eq!(run(true, whole, 0, 4).1, Scanned::Unmeasured);
}

proptest! {
    #[test]
    fn reading_always_ends(top in 0u32..4, count in 1u32..5, upward in any::<bool>(), fail in 0u32..12) {
        let (_, _, read) = run(upward, Span { top, count: count.min(4u32.saturating_sub(top)).max(1) }, fail, 0);
        prop_assert!(read <= 4);
    }
}
