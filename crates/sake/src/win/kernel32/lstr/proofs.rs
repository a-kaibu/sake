//! lstrcatA の書き込みの順 (`backward_write`) の、任意の書き先の終わりと長さ 0..3 の写す列についての性質。
//! 書き先の終わりの探し方、読み元を読み切ってから書くこと、読めない・書けない所での止まり方と Windows 実機との
//! 照合は guest/lstr.c の縦断試験。

use super::Encoding;
use super::next_unit;
use crate::guest::Va;

/// lstrcpyA・lstrlenA と lstrcpyW・lstrlenW の終わりの見分けと次の単位: A は 1 バイトの 0 だけ (後ろのバイトは見ない)、W は 2 バイトとも 0。
#[kani::proof]
#[kani::unwind(3)]
fn lstrcpy_unit_ends() {
    let one: [u8; 2] = kani::any();
    assert_eq!(Encoding::Ansi.ends(one), one[0] == 0);
    assert_eq!(Encoding::Wide.ends(one), one == [0, 0]);
    assert_eq!(Encoding::Ansi.unit_len(), 1);
    assert_eq!(Encoding::Wide.unit_len(), 2);
    let at: u32 = kani::any();
    assert_eq!(next_unit(Encoding::Ansi, Va::new(at)).get(), at.wrapping_add(1));
    assert_eq!(next_unit(Encoding::Wide, Va::new(at)).get(), at.wrapping_add(2));
}

