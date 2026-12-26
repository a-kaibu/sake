use super::{CHAR_KEYS, Keys, us_char};
use sake_input_core::key::Vk;

/// 測った VkKeyScanW の全ての答えは、その修飾を押して打てばその字に戻る (WCH_NONE の 0xF000 の他)。
#[test]
fn every_typed_char_comes_back() {
    let mut checked = 0usize;
    for &(unit, answer) in &CHAR_KEYS {
        let [vk, state] = answer.to_le_bytes();
        let mut bytes = [0u8; 256];
        bytes[0x10] = (state & 1) << 7;
        bytes[0x11] = (state & 2) << 6;
        if unit != 0xF000 {
            assert_eq!(us_char(Vk(vk), &Keys::from_bytes(bytes)).map(u16::from), Some(unit), "{unit:#06x}");
            checked = checked.saturating_add(1);
        }
    }
    assert_eq!(checked, 128);
}
