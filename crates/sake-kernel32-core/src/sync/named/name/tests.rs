use proptest::prelude::*;
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::sync::named::tests::World;

proptest! {
    /// 印の無い名前はそのまま、`Global\\` は全体の名前空間を指して印を外す。
    #[test]
    fn names_keep_their_text_and_namespace(text in "[a-zA-Z0-9_.]{1,12}", global: bool, wide_text: bool) {
        let full = if global { format!("Global\\{text}") } else { text.clone() };
        let mut world = World::default();
        let name = if wide_text {
            world.bytes.put(0x1000, &full.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>());
            NameAt::Wide(Va::new(0x1000))
        } else {
            world.bytes.put(0x1000, format!("{full}\0").as_bytes());
            NameAt::Ansi(Va::new(0x1000))
        };
        let read = read_name(Guest::sole(&mut world.bytes), name, CodePage::Western).unwrap();
        prop_assert!(read.given());
        let found = read.into_opening().unwrap();
        prop_assert_eq!(found, ObjectName { global, text: text.encode_utf16().collect() });
    }

    /// NULL と空は作る関数では名前無し、開く関数ではそれぞれのエラー。
    #[test]
    fn missing_names_are_answered_by_kind(wide_text: bool) {
        let mut world = World::default();
        world.bytes.put(0x1000, &[0, 0]);
        let at = |addr| if wide_text { NameAt::Wide(Va::new(addr)) } else { NameAt::Ansi(Va::new(addr)) };
        for (addr, error) in [(0, WinError::INVALID_PARAMETER), (0x1000, WinError::INVALID_HANDLE)] {
            let read = read_name(Guest::sole(&mut world.bytes), at(addr), CodePage::Western).unwrap();
            prop_assert!(!read.given());
            prop_assert_eq!(read.into_creation(), Ok(None));
            let read = read_name(Guest::sole(&mut world.bytes), at(addr), CodePage::Western).unwrap();
            prop_assert_eq!(read.into_opening(), Err(error));
        }
    }
}
