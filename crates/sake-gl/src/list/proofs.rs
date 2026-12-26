//! リストの名前の続きの Kani の証明: 続きの分け方が、名前の数え方と同じ。

use super::{rest, spans};

/// 続きの中の名前か。
fn within([first, second]: [Option<(u32, u32)>; 2], name: u32) -> bool {
    let holds = |span: Option<(u32, u32)>| matches!(span, Some((from, to)) if from <= name && name <= to);
    let (first, second) = (holds(first), holds(second));
    assert!(!(first && second));
    first || second
}

/// 回る続きは、初めの名前からの差が数より小さい名前だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_list_spans() {
    let (first, count, name): (u32, u32, u32) = kani::any();
    assert!(within(spans(first, count), name) == (name.wrapping_sub(first) < count));
}

/// 残りは、前の続きの中で、除く続きの外の名前だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_list_rest() {
    let (start, end, from, to, name): (u32, u32, u32, u32, u32) = kani::any();
    kani::assume(start <= end && from <= to);
    let (held, gone) = (start <= name && name <= end, from <= name && name <= to);
    assert!(within(rest((start, end), (from, to)), name) == (held && !gone));
}
