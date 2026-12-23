//! 437 の表の証明。

use super::oem437_unit;

/// どの二つのバイトも、同じ文字になるのは同じバイトのときだけで、ASCII になるのは同じ値の ASCII だけ。
#[kani::proof]
#[kani::unwind(2)]
fn oem437_letters() {
    let (one, other): (u8, u8) = (kani::any(), kani::any());
    assert_eq!(oem437_unit(one) == oem437_unit(other), one == other);
    assert_eq!(oem437_unit(one) < 0x80, one < 0x80);
    if one < 0x80 {
        assert_eq!(oem437_unit(one), u16::from(one));
    }
}
