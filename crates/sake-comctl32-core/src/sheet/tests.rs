//! プロパティシートのページの欄の形の性質。

use super::redirect::{Direction, Skipping};
use super::{AT_HEADING, AT_TEMPLATE, Counted, Duties, Header, acceptable, narrowed, recounted, text_fields};
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};

/// 受ける値・境の値・整数の端の混ざる大きさ。
fn sizes() -> impl Strategy<Value = u32> {
    prop_oneof![36u32..52, 4090u32..4100, any::<u32>()]
}

/// 下の旗と、上の旗の立つことのある旗。
fn flags() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..0x8_0000, (0u32..32).prop_map(|bit| 1 << bit), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn pages_are_taken_within_the_measured_sizes_and_flags(size in sizes(), flags in flags()) {
        let known = (0..19).fold(0u32, |mask, bit| mask | 1 << bit);
        prop_assert_eq!(acceptable(Header { size, flags }), (40..=4096).contains(&size) && flags | known == known);
    }

    #[test]
    fn copied_fields_follow_the_flags(flags in flags()) {
        // 欄ごとに、旗と位置の表 (ひな型は旗が無いとき)。
        let table = [(0x0001u32, 12u32, false), (0x0004, 16, true), (0x0008, 20, true), (0x1000, 40, true), (0x2000, 44, true)];
        let expected = table.map(|(bit, at, wanted)| ((flags & bit != 0) == wanted).then_some(at));
        prop_assert_eq!(text_fields(flags), expected);
    }

    #[test]
    fn release_duties_need_their_flag_and_address(flags in flags(), callback in prop_oneof![0u32..2, any::<u32>()], references in prop_oneof![0u32..2, any::<u32>()]) {
        let duties = Duties { flags, callback, references };
        prop_assert_eq!(duties.call(), (flags & 0x80 != 0 && callback != 0).then_some(callback));
        prop_assert_eq!(duties.counted(), (flags & 0x40 != 0 && references != 0).then_some(references));
    }
    #[test]
    fn wide_copies_keep_the_low_flags(flags: u32) {
        prop_assert_eq!(narrowed(flags), flags % 0x4000);
    }

    #[test]
    fn skipping_picks_the_named_or_neighbouring_page(answer in prop_oneof![0u32..6, proptest::strategy::Just(u32::MAX)], templates in proptest::collection::vec(0u32..6, 1..5), asked in 0usize..5, fallback in 0usize..5, back: bool) {
        let direction = if back { Direction::Back } else { Direction::Forward };
        let found = Skipping { answer, asked, fallback, direction, templates: &templates }.target();
        if answer == u32::MAX {
            let beside = if back { asked.checked_sub(1) } else { asked.checked_add(1) };
            let beside = beside.filter(|&index| index < templates.len());
            prop_assert_eq!(found, beside.or(Some(fallback)));
        } else {
            prop_assert_eq!(found, templates.iter().position(|&template| template == answer));
        }
    }

    #[test]
    fn counting_up_and_down_returns(value: u32) {
        let up = recounted(value, Counted(1));
        prop_assert_eq!(recounted(up, Counted(u32::MAX)), value);
        prop_assert_eq!(u64::from(up), (u64::from(value) + 1) % (1 << 32));
    }
}

#[test]
fn headings_start_after_the_first_version() {
    assert_eq!((text_fields(0)[0], text_fields(0x1000)[3]), (Some(AT_TEMPLATE), Some(AT_HEADING)));
}
