//! キーの名前と配列の一覧の性質。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, Hkl, Number};
use sake_winapi::guest::{Ptr, Va};

use super::{activate, key_name_a, key_name_w, layout_list, vk_key_scan_a, vk_key_scan_ex_a, vk_key_scan_ex_w, vk_key_scan_w};
use crate::keyboard::HKL_US;
use crate::keyboard::testing::{OUT, keyboard, memory, taken};
use crate::keyboard::calls::Keyboard;
use crate::layout::key_name;

proptest! {
    #[test]
    fn a_letter_scans_back_to_its_key(letter in b'a'..=b'z', high in 0u32..0x100) {
        let mut memory = memory(&[0; 256]);
        let key = u32::from(letter.to_ascii_uppercase());
        for call in [vk_key_scan_a, vk_key_scan_w] {
            let text = Number(u32::from(letter) | (high << 16));
            prop_assert_eq!(call(keyboard(&mut memory), (text,)).ok().map(|answer| answer.value), Some(key));
        }
        for call in [vk_key_scan_ex_a, vk_key_scan_ex_w] {
            let text = Number(u32::from(letter));
            prop_assert_eq!(call(keyboard(&mut memory), (text, Hkl(HKL_US))).ok().map(|answer| answer.value), Some(key));
            prop_assert!(call(keyboard(&mut memory), (text, Hkl(1))).is_err());
        }
    }

    #[test]
    fn a_key_name_is_cut_to_its_room(scan in 0u32..0x100, room in 1u32..40) {
        let mut memory = memory(&[0; 256]);
        let lparam = scan << 16;
        let name = key_name(lparam).map_or(&[][..], str::as_bytes);
        let wanted = name.len().min(usize::try_from(room.saturating_sub(1))?);
        let args = (Number(lparam), Va::new(OUT), DataLength(room));
        let narrow = key_name_a(keyboard(&mut memory), args).ok().map(|answer| answer.value);
        prop_assert_eq!(narrow, Some(u32::try_from(wanted)?));
        let mut bytes = name.iter().take(wanted).copied().collect::<Vec<u8>>();
        bytes.push(0);
        prop_assert_eq!(taken(&memory, bytes.len()), bytes.clone());
        let wide = key_name_w(keyboard(&mut memory), args).ok().map(|answer| answer.value);
        prop_assert_eq!(wide, Some(u32::try_from(wanted)?));
    }

    #[test]
    fn the_layout_list_has_one_entry(count in 1u32..100, wide_program in any::<bool>()) {
        let mut memory = memory(&[0; 256]);
        let state = Keyboard { wide_program, ..keyboard(&mut memory) };
        let answer = layout_list(state, (DataLength(count), Ptr::new(u64::from(OUT)))).ok().map(|answer| answer.value);
        prop_assert_eq!(answer, Some(1));
        let mut wanted = HKL_US.to_le_bytes().to_vec();
        wanted.resize(if wide_program { 8 } else { 4 }, 0);
        wanted.push(0xEE);
        prop_assert_eq!(taken(&memory, wanted.len()), wanted);
    }

    #[test]
    fn only_known_layouts_switch(hkl in prop_oneof![0u32..4, Just(0x0409), Just(HKL_US), any::<u32>()]) {
        let mut memory = memory(&[0; 256]);
        let answer = activate(keyboard(&mut memory), (Hkl(hkl), Flags(0))).ok().map(|answer| answer.value);
        let known = hkl < 2 || hkl == 0x0409 || hkl == HKL_US;
        prop_assert_eq!(answer, Some(if known { HKL_US } else { 0 }));
        prop_assert!(activate(keyboard(&mut memory), (Hkl(hkl), Flags(1))).is_err());
    }
}
