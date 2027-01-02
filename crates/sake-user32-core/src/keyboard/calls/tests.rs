//! キーボードの関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, Hkl, Number, ScanCode, ThreadNumber, ValueType, VirtualKey};
use sake_winapi::guest::{Guest, Va};

use super::{
    keyboard_state, keyboard_type, layout, layout_name, layout_name_w, load_layout, map_key, map_key_ex, read_state, to_ascii, to_ascii_ex, to_unicode, to_unicode_ex, us_layout,
};
use crate::keyboard::testing::{KEYS, OUT, keyboard, memory, taken};
use crate::keyboard::{HKL_US, NAME_US, NAME_US_WIDE, queueless};

proptest! {
    #[test]
    fn only_the_us_layout_is_accepted(hkl in any::<u32>()) {
        prop_assert_eq!(us_layout(Hkl(hkl)).is_ok(), hkl == 0 || hkl == HKL_US);
    }

    #[test]
    fn only_the_own_thread_has_a_layout(thread in 0u32..16) {
        let mut memory = memory(&[0; 256]);
        let answer = layout(keyboard(&mut memory), (ThreadNumber(thread),));
        prop_assert_eq!(answer.ok().map(|answer| answer.value), (thread == 0 || thread == 7).then_some(HKL_US));
    }

    #[test]
    fn only_the_us_layout_is_loaded(flags in 0u32..256, name in "[0-9]{8}") {
        let mut memory = memory(&[0; 256]);
        for (&byte, at) in name.as_bytes().iter().chain([&0]).zip(OUT..) {
            memory.insert(at, byte);
        }
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let answer = load_layout(Guest::new(&mut memory, process), (Va::new(OUT), Flags(flags)));
        prop_assert_eq!(answer.is_ok(), flags & !0x83 == 0 && name == "00000409");
    }

    #[test]
    fn the_keys_are_read_and_written_back(keys in any::<[u8; 32]>()) {
        let mut bytes = [0; 256];
        for (to, from) in bytes.iter_mut().zip(keys) {
            *to = from;
        }
        let mut memory = memory(&bytes);
        prop_assert_eq!(read_state(&mut keyboard(&mut memory).guest, Va::new(KEYS)).ok(), Some(bytes));
        prop_assert!(keyboard_state(keyboard(&mut memory), (Va::new(OUT),)).is_ok());
        prop_assert_eq!(taken(&memory, 256), queueless().to_vec());
    }

    #[test]
    fn a_bad_mapping_kind_fails(code in 0u32..512, kind in 5u32..100, hkl in any::<u32>()) {
        let mut memory = memory(&[0; 256]);
        let plain = map_key(keyboard(&mut memory), (Number(code), ValueType(kind))).ok();
        prop_assert_eq!(plain.map(|answer| (answer.value, answer.error.is_some())), Some((0, true)));
        let ex = map_key_ex(keyboard(&mut memory), (Number(code), ValueType(kind), Hkl(hkl)));
        prop_assert_eq!(ex.is_ok(), hkl == 0 || hkl == HKL_US);
    }

    /// A から Z の仮想キーは、何も押していなければ小文字になる。
    #[test]
    fn a_pressed_key_becomes_one_character(vk in 0x41u32..=0x5A, len in 1u32..=8) {
        let mut memory = memory(&[0; 256]);
        let letter = vk.to_le_bytes()[0].to_ascii_lowercase();
        let keys = Va::new(KEYS);
        let out = Va::new(OUT);
        let ascii = (VirtualKey(vk), ScanCode(0), keys, out, Flags(0));
        prop_assert_eq!(to_ascii(keyboard(&mut memory), ascii).ok().map(|answer| answer.value), Some(1));
        prop_assert_eq!(taken(&memory, 1), vec![letter]);
        let ex = (VirtualKey(vk), ScanCode(0x8000), keys, out, Flags(0), Hkl(0));
        prop_assert_eq!(to_ascii_ex(keyboard(&mut memory), ex).ok().map(|answer| answer.value), Some(0));
        let unicode = (VirtualKey(vk), ScanCode(0), keys, out, DataLength(len), Flags(0));
        prop_assert_eq!(to_unicode(keyboard(&mut memory), unicode).ok().map(|answer| answer.value), Some(1));
        let mut wanted = vec![0; usize::try_from(len)?.saturating_mul(2)];
        if let Some(first) = wanted.first_mut() {
            *first = letter;
        }
        prop_assert_eq!(taken(&memory, wanted.len()), wanted);
        let ex = (VirtualKey(vk), ScanCode(0), keys, out, DataLength(len), Flags(0), Hkl(HKL_US));
        prop_assert_eq!(to_unicode_ex(keyboard(&mut memory), ex).ok().map(|answer| answer.value), Some(1));
    }

    #[test]
    fn the_keyboard_type_has_three_answers(kind in 0u32..16) {
        let mut memory = memory(&[0; 256]);
        let answer = keyboard_type(keyboard(&mut memory), (ValueType(kind),)).ok().map(|answer| answer.value);
        prop_assert_eq!(answer, Some(match kind { 0 => 4, 2 => 12, _ => 0 }));
    }
}

#[test]
fn the_layout_name_is_written() {
    let mut memory = memory(&[0; 256]);
    assert!(layout_name(keyboard(&mut memory), (Va::new(OUT),)).is_ok());
    assert_eq!(taken(&memory, NAME_US.len()), NAME_US);
}

#[test]
fn the_wide_layout_name_is_written() {
    let mut memory = memory(&[0; 256]);
    assert!(layout_name_w(keyboard(&mut memory), (Va::new(OUT),)).is_ok());
    assert_eq!(taken(&memory, NAME_US_WIDE.len()), NAME_US_WIDE);
}
