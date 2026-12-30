//! 面に持たせる値の証明。

use super::private_room;

/// 面に付けたデータの写し: 渡された大きさが足りるときだけ DD_OK。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_private_data_needs_room() {
    let (needed, room): (u32, u32) = kani::any();
    let result = private_room(needed, room);
    assert_eq!(result == 0, needed <= room);
    assert!(result == 0 || result == 0x8876_02b2);
}
