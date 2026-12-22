//! 線の旗の読み方の証明。

use super::{Flags, stretches};

/// どの語でも、二つの桁だけが旗になる。
#[kani::proof]
fn d2d_marks_read_flags() {
    let flags: u32 = kani::any();
    let mark = Flags::of(flags);
    assert!(mark.hidden == (flags % 2 == 1));
    assert!(mark.round == (flags / 2 % 2 == 1));
    assert!((mark == Flags::PLAIN) == (flags & 3 == 0));
}

/// 四本までの線のどの旗でも、範囲の中は引く線だけで、範囲の外は引かない線だけ。隣り合う範囲の間には引かない線がある。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_marks_split_runs() {
    let hidden: [bool; 4] = kani::any();
    let marks = hidden.map(|hidden| Flags { hidden, round: false });
    let runs = stretches(&marks);
    let mut at = 0;
    for [from, to] in &runs {
        assert!(from < to && *to <= 4);
        assert!(*from >= at && (at == 0 || *from > at));
        at = *to;
    }
    let index: usize = kani::any_where(|index| *index < 4);
    assert!(hidden[index] != runs.iter().any(|[from, to]| (*from..*to).contains(&index)));
}
