//! 文字の滑らかさの、全ての値についての性質。

use super::Hint;

/// 番号 1 から 5 だけに滑らかさがある。初めの文章が既定のときだけ、既定は ClearType。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_text_hints() {
    let value: u32 = kani::any();
    let given = Hint::given(value);
    assert!(given.is_some() == (1..=5).contains(&value));
    assert!(Hint::system(given) == if given.is_some() { Hint::Solid } else { Hint::Color });
}
