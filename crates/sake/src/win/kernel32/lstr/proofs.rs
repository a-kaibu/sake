//! lstrcatA の書き込みの順 (`backward_write`) の、任意の書き先の終わりと長さ 0..3 の写す列についての性質。
//! 書き先の終わりの探し方、読み元を読み切ってから書くこと、読めない・書けない所での止まり方と Windows 実機との
//! 照合は guest/lstr.c の縦断試験。

use super::{Unit, backward_write};

/// lstrcpyA と lstrcpyW の終わりの見分け: A は 1 バイトの 0 だけ (後ろのバイトは見ない)、W は 2 バイトとも 0。
#[kani::proof]
#[kani::unwind(3)]
fn lstrcpy_unit_ends() {
    let one: [u8; 2] = kani::any();
    assert_eq!(Unit::Byte.ends(one), one[0] == 0);
    assert_eq!(Unit::Wide.ends(one), one == [0, 0]);
    assert_eq!(Unit::Byte.bytes(), 1);
    assert_eq!(Unit::Wide.bytes(), 2);
    assert_eq!(Unit::Byte.len(), 1);
    assert_eq!(Unit::Wide.len(), 2);
}

#[kani::proof]
#[kani::unwind(5)]
fn lstrcat_backward_writes() {
    let end: u32 = kani::any();
    let bytes: [u8; 3] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let tail = &bytes[..length];
    let at: usize = kani::any();
    if at >= length {
        assert!(backward_write(end, tail, at).is_none());
        return;
    }
    let from_back = length - 1 - at;
    // 後ろのバイトから書くので、書けない所で止まれば、それより後ろだけが書いてある。
    let Some((place, byte)) = backward_write(end, tail, at) else { panic!("長さより前の書き込みはある") };
    assert_eq!(place.get(), end.wrapping_add(from_back as u32));
    assert_eq!(byte, tail[from_back]);
}
