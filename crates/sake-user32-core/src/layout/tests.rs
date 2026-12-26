use proptest::prelude::*;
use sake_input_core::key::Vk;

use super::{CHAR_KEYS, Keys, Mapping, NAME_EITHER_SIDE, key_name, map, name_index, typed_by, unprefixed, us_char};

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

/// 測った字と、表に無いかもしれない任意の字が混ざる。
fn unit() -> impl Strategy<Value = u16> {
    prop_oneof![prop::sample::select(CHAR_KEYS.map(|(unit, _)| unit).to_vec()), any::<u16>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_the_five_mapping_types_are_taken(code in prop_oneof![0u32..8, any::<u32>()]) {
        let all = [Mapping::VkToScan, Mapping::ScanToVk, Mapping::VkToChar, Mapping::ScanToVkEx, Mapping::VkToScanEx];
        let want = all.into_iter().zip(0u32..).find(|&(_, number)| number == code).map(|(kind, _)| kind);
        prop_assert_eq!(Mapping::from_code(code), want);
    }

    #[test]
    fn a_found_typing_answer_types_the_unit(unit in unit()) {
        let measured = CHAR_KEYS.iter().find(|&&(listed, _)| listed == unit).map(|&(_, answer)| answer);
        prop_assert_eq!(typed_by(unit), measured);
        if let Some(answer) = measured.filter(|_| unit != 0xF000) {
            let [vk, state] = answer.to_le_bytes();
            let mut bytes = [0u8; 256];
            bytes[0x10] = (state & 1) << 7;
            bytes[0x11] = (state & 2) << 6;
            prop_assert_eq!(us_char(Vk(vk), &Keys::from_bytes(bytes)).map(u16::from), Some(unit));
        }
    }

    #[test]
    fn a_key_name_depends_only_on_its_scan_bits(lparam in any::<u32>()) {
        let [low, high] = name_index(lparam).to_le_bytes();
        let canonical = u32::from(low) << 16 | u32::from(high) << 24 | (lparam & NAME_EITHER_SIDE);
        prop_assert_eq!(key_name(lparam), key_name(canonical));
        prop_assert!(key_name(lparam).is_none_or(|name| !name.is_empty() && name.is_ascii()));
    }

    #[test]
    fn the_plain_scan_code_is_the_low_byte_of_the_extended_one(vk in prop_oneof![0u32..256, any::<u32>()]) {
        let extended = map(vk, Mapping::VkToScanEx).and_then(|scan| u16::try_from(scan).ok());
        prop_assert_eq!(map(vk, Mapping::VkToScan), extended.map(unprefixed));
    }
}
