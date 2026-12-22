//! 線の旗の読み方の証明。

use super::{Flags, stretch};

/// どの語でも、二つの桁だけが旗になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_marks_read_flags() {
    let flags: u32 = kani::any();
    let mark = Flags::of(flags);
    assert!(mark.hidden == (flags % 2 == 1));
    assert!(mark.round == (flags / 2 % 2 == 1));
    assert!((mark == Flags::PLAIN) == (flags & 3 == 0));
}

/// 四本の線のどの旗と、どの始めの番号でも、範囲の中は引く線だけで、始めの番号から範囲までの間は引かない線だけ。範囲の次は引かない線か並びの端で、範囲が
/// 無ければ引く線は残っていない。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_marks_split_runs() {
    let hidden: [bool; 4] = kani::any();
    let marks = hidden.map(|hidden| Flags { hidden, round: false });
    let from: usize = kani::any_where(|from| *from <= 4);
    let index: usize = kani::any_where(|index| *index < 4);
    match stretch(&marks, from) {
        Some([start, end]) => {
            assert!(from <= start && start < end && end <= 4);
            assert!(!(start..end).contains(&index) || !hidden[index]);
            assert!(!(from..start).contains(&index) || hidden[index]);
            assert!(end == 4 || hidden[end]);
        }
        None => assert!(index < from || hidden[index]),
    }
}
