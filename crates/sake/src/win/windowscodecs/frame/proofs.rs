//! 絵の写しの順の性質。Windows 実機との照合は guest/wicframe.c。

use sake_image::{Reading, Shrink};

use super::{Progress, Turn, turn_of};

/// 全ての行で: 初めの写しは `First` で、写し終えた行へ戻るか割合を変えるときだけ `Back`。
#[kani::proof]
#[kani::unwind(2)]
fn wic_copies_go_on_or_back() {
    let (last, first): (u32, u32) = (kani::any(), kani::any());
    kani::assume(last < u32::MAX);
    assert_eq!(turn_of(None, Shrink::Whole, first), Turn::First);
    let progress = Progress { shrink: Shrink::Whole, reading: Reading::after(last) };
    let turn = turn_of(Some(progress), Shrink::Whole, first);
    assert_eq!(turn, if first <= last { Turn::Back } else { Turn::On });
    assert_eq!(turn_of(Some(progress), Shrink::Half, first), Turn::Back);
}
