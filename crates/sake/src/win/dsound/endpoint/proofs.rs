//! 音を出す装置を指す GUID (`plays`) の性質。Windows 実機との照合は guest/dsguid.c の縦断試験。

use super::{ENUM_DEVICES, plays};

/// 音を出す装置を指すのは、全て 0・二つの既定の再生の GUID と、列挙の知らせる GUID のちょうど七つ。録音の既定の GUID は指さない。
#[kani::proof]
#[kani::unwind(18)]
fn dsound_device_guids() {
    let wanted: u128 = kani::any();
    let fixed = |data1: u128| 0x035c_2b8f_da4d_f1aa_47ed_9c6d_0000_0000 | data1;
    let mut listed = false;
    for device in &ENUM_DEVICES {
        listed |= device.guid.is_some_and(|guid| u128::from_le_bytes(guid) == wanted);
    }
    let named = wanted == 0 || wanted == fixed(0xdef0_0000) || wanted == fixed(0xdef0_0002) || listed;
    assert_eq!(plays(wanted.to_le_bytes()), named);
    assert!(!plays(fixed(0xdef0_0001).to_le_bytes()) && !plays(fixed(0xdef0_0003).to_le_bytes()));
}
