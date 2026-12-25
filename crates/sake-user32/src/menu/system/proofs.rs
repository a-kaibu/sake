//! RemoveMenu・DeleteMenu の旗の読み方 (`placed`) の性質。Windows 実機との照合は guest/menuodd.c・menuflag.c の縦断試験。

use super::placed;

/// 上位の 16 ビットの旗はどれも拒み、他は MF_BYPOSITION (0x400) だけで決まる。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_removed_menu_index() {
    let flags: u32 = kani::any();
    assert_eq!(placed(flags), if flags > 0xFFFF { None } else { Some(flags & 0x400 == 0x400) });
}
