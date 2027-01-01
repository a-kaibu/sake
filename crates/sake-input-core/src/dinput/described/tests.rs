use proptest::prelude::*;

use super::super::custom::{Kind, Part};
use super::super::guids::KEY;
use super::super::keyboard::{STATE_LEN, Sizes};
use super::super::layout::Layout;
use super::{Described, describe};

/// `c_dfDIKeyboard` の `index` 番目。
fn key(index: u32) -> Part {
    Part { guid: Some(KEY), offset: index, kind: 0x8000_000C | index.wrapping_mul(0x100), flags: 0 }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_a_standard_format_reads_every_object(table in any::<u32>()) {
        let mut read = Vec::new();
        let words = [Sizes::NARROW.format, Sizes::NARROW.object, 2, STATE_LEN, STATE_LEN, table];
        let described = describe((words, Sizes::NARROW), Kind::Keyboard, |at| {
            read.push(at);
            Ok::<_, ()>(key(at.wrapping_sub(table) / Sizes::NARROW.object))
        });
        prop_assert_eq!(described, Ok(Described::Standard(Layout::Keyboard)));
        let all: Vec<u32> = (0..STATE_LEN).map(|index| table.wrapping_add(index.wrapping_mul(Sizes::NARROW.object))).collect();
        prop_assert_eq!(read, all);
    }

    #[test]
    fn prop_a_size_is_checked_before_the_table_is_read(object_size in prop_oneof![Just(Sizes::NARROW.object), any::<u32>()], data_size in prop_oneof![0..0x2_0000_u32, any::<u32>()], count in 1..4_u32) {
        let words = [Sizes::NARROW.format, object_size, 1, data_size, count, 0];
        let described = describe((words, Sizes::NARROW), Kind::Mouse, |_| Err(()));
        let want = if object_size != Sizes::NARROW.object || (0x1_0000 < data_size && data_size < 0x7FFF_FFFC) {
            Described::Unmeasured
        } else if data_size >= 0x7FFF_FFFC {
            Described::Overflow
        } else {
            Described::NullTable
        };
        prop_assert_eq!(described, Ok(want));
    }
}
