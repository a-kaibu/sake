//! W のクラスの照会の性質。

use proptest::prelude::*;
use sake_kernel32_core::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hinstance;
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::{GetClassInfoWide, View, wide_info};
use crate::classes::{Class, ClassIcons, Registration, Usage};
use crate::testing::{guest_of, memory_at};

/// 実行ファイルのモジュール。
const BASE: u32 = 0x40_0000;

fn class(style: u32, window_extra: u32) -> Class {
    Class {
        encoding: Encoding::Wide, key: Box::from(&b"MAIN"[..]), name: b"Main".to_vec(), atom: 0xC001, instance: BASE, proc_addr: 0x40_1000, style, window_extra,
        icons: ClassIcons::registered(Registration { big: 0, small: 0 }), background: 6, cursor: 7, menu_name: None, windows: Usage::default(),
    }
}

proptest! {
    #[test]
    fn a_found_class_is_described(style in any::<u32>(), window_extra in any::<u32>()) {
        let classes: BTreeMap<u16, Class> = std::iter::once((0xC001, class(style, window_extra))).collect();
        let extras = BTreeMap::new();
        let name = [u32::from(b'm') | u32::from(b'a') << 16, u32::from(b'i') | u32::from(b'n') << 16, 0];
        let mut memory = memory_at(0x2_0000, &name);
        memory.extend(memory_at(0x3_0000, &[0; 12]));
        let view = View { classes: &classes, extras: &extras, image_base: BASE, guest: guest_of(&mut memory) };
        let args = (Hinstance(BASE), Va::new(0x2_0000), Va::new(0x3_0000));
        let Ok(Step::Done(answer)) = GetClassInfoWide::<false>::start(view, args) else { panic!("答える") };
        prop_assert_eq!(answer.value, 0xC001);
        let written = guest_of(&mut memory).words::<10>(Va::new(0x3_0000)).expect("読める");
        let fields = wide_info(classes.get(&0xC001).expect("在る"), Hinstance(BASE), 0, Va::new(0x2_0000));
        prop_assert_eq!(written.as_slice(), fields.get(1..11).expect("10 語"));
    }
}
