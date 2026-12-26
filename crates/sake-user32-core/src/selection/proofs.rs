//! EM_SETSEL の収め方の、任意の引数についての証明。

use super::Selection;

/// EM_SETSEL の後の選択は、どの引数でも始め ≦ 終わり ≦ 長さで、-1 の始めは前の終わりに揃う。
#[kani::proof]
#[kani::unwind(1)]
fn user_edit_selection() {
    let len: u32 = kani::any();
    let before = Selection::default().chosen(kani::any()..kani::any(), len);
    let (_, end) = before.ends();
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    let (first, last) = before.chosen(from..to, len).ends();
    assert!(first <= last && last <= len);
    if from == u32::MAX {
        assert_eq!((first, last), (end, end));
    } else {
        assert_eq!((first, last), (from.min(to).min(len), from.max(to).min(len)));
    }
}
