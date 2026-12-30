//! 文字列の読み方の性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Va;

use super::Text;
use crate::testing::{guest_of, memory_at};

const AT: u32 = 0x0001_0000;

proptest! {
    /// 1252 の ASCII とワイドは、同じ文字を読む。
    #[test]
    fn names_read_in_the_code_page(units in prop::collection::vec(1u8..128, 0..12)) {
        let mut wide: Vec<u8> = units.iter().flat_map(|&unit| [unit, 0]).collect();
        wide.extend([0, 0]);
        let mut narrow = units.clone();
        narrow.push(0);
        let expected: Vec<u16> = units.iter().map(|&unit| u16::from(unit)).collect();
        for (text, bytes) in [(Text::Wide, wide), (Text::Ansi(CodePage::Western), narrow)] {
            let mut memory = memory_at(AT, &[]);
            for (at, byte) in (AT..).zip(&bytes) {
                memory.insert(at, *byte);
            }
            prop_assert_eq!(text.read(&mut guest_of(&mut memory), Va::new(AT)).ok(), Some(expected.clone()));
        }
    }
}
