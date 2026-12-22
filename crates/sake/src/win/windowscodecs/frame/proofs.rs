//! 絵の写しの順の性質。Windows 実機との照合は guest/wicframe.c。

use super::{Progress, Turn, turn_of};

/// 全ての行で: 初めの写しは `First` で、写し終えた行へ戻るときだけ `Back`。測っていない順の後は決めつけない。
#[kani::proof]
#[kani::unwind(2)]
fn wic_copies_go_on_or_back() {
    let (next, first, mixed): (u32, u32, bool) = (kani::any(), kani::any(), kani::any());
    assert_eq!(turn_of(None, first, mixed), Turn::First);
    assert_eq!(turn_of(Some(Progress::Unsure), first, mixed), Turn::Unsure);
    let turn = turn_of(Some(Progress::Until(next)), first, mixed);
    assert_eq!(turn == Turn::Unsure, mixed);
    assert_eq!(turn == Turn::Back, !mixed && first < next);
    assert_eq!(turn == Turn::On, !mixed && first >= next);
}
