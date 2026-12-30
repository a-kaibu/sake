//! 表の位置の証明。

use super::Slot;

/// 任意の字とバイトで、最初の字より前だけを断り、他は差であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_fnt_slot() {
    let (first, byte): (u8, u8) = kani::any();
    assert_eq!(Slot { first, byte }.index(), (byte >= first).then(|| usize::from(byte - first)));
}
