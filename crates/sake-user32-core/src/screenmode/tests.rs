//! どの引数でも成り立つ性質の試験。

use sake_geom::Size;
use sake_winapi::encoding::Encoding;
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Index};
use sake_winapi::guest::{Guest, Va};

use super::{BARE, CURRENT, Kind, REGISTRY, Screens, Setting, View, enum_display_settings_a, enum_display_settings_ex_a, enum_display_settings_ex_w, enum_display_settings_w, pieces, setting};

const AT: u32 = 0x1000;

fn kind(picked: u8) -> Kind {
    match picked {
        0 => Kind::Current,
        1 => Kind::Bare,
        _ => Kind::Listed,
    }
}

proptest! {
    #[test]
    fn listed_modes_by_program_width(index in 0u32..64, wide in any::<bool>()) {
        let listed = if wide { 13 } else { 39 };
        let screens = Screens { now: Size { width: 1, height: 2 }, home: Size { width: 3, height: 4 } };
        let found = setting(index, screens, wide);
        prop_assert_eq!(found.is_some(), index < listed);
        prop_assert!(found.is_none_or(|found| found.kind == Kind::Listed && found.bits >= 8));
        prop_assert_eq!(setting(CURRENT, screens, wide).map(|found| found.size), Some(Size { width: 1, height: 2 }));
        prop_assert_eq!(setting(REGISTRY, screens, wide).map(|found| found.size), Some(Size { width: 3, height: 4 }));
        prop_assert_eq!(setting(BARE, screens, wide).map(|found| found.bits), Some(0));
    }

    #[test]
    fn pieces_stay_inside(picked in 0u8..3, wide in any::<bool>(), len in 0u32..300) {
        let text = if wide { Encoding::Wide } else { Encoding::Ansi };
        let setting = Setting { kind: kind(picked), bits: 32, size: Size { width: 640, height: 480 } };
        let mut end = 0;
        for (at, bytes) in pieces(setting, text, len) {
            prop_assert!(at >= end && !bytes.is_empty());
            end = at.saturating_add(u32::try_from(bytes.len()).unwrap());
        }
        prop_assert!(end <= len);
    }

    /// 答えは番号の有無で決まり、失敗の Ex は何も書かない。
    #[test]
    fn answers_and_failures(index in 0u32..50, which in 0u8..4) {
        let wide = which % 2 == 1;
        let (size_at, size) = if wide { (68, 220) } else { (36, 156) };
        let mut memory: BTreeMap<u32, u8> = (AT..).take(220).map(|at| (at, 0xCC)).collect();
        for (at, byte) in (AT.saturating_add(size_at)..).zip(u32::to_le_bytes(size)) {
            memory.insert(at, byte);
        }
        let before = memory.clone();
        let view = View { screens: Screens { now: Size { width: 1024, height: 768 }, home: Size { width: 1024, height: 768 } }, wide_program: false, guest: Guest::sole(&mut memory) };
        let (device, devmode) = (Va::new(0), Va::new(AT));
        let answer = match which {
            0 => enum_display_settings_a(view, (device, Index(index), devmode)),
            1 => enum_display_settings_w(view, (device, Index(index), devmode)),
            2 => enum_display_settings_ex_a(view, (device, Index(index), devmode, Flags(0))),
            _ => enum_display_settings_ex_w(view, (device, Index(index), devmode, Flags(0))),
        };
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(index < 39)));
        if index >= 39 && which >= 2 {
            prop_assert_eq!(memory, before);
        }
    }
}
