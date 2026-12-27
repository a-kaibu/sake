use proptest::prelude::*;

use super::{Entry, FIRST_FRAME, Stack, Template, at_first_frame};
use crate::memory::alloc::GRANULE;

proptest! {
    #[test]
    fn the_first_frame_sits_under_the_top(pages in 0u32..0xF000, len in 1u32..0x100) {
        let stack = Stack { base: pages.saturating_mul(GRANULE), len: len.saturating_mul(GRANULE) };
        prop_assert_eq!(stack.top(), stack.base.wrapping_add(stack.len));
        prop_assert_eq!(stack.first_esp().wrapping_add(FIRST_FRAME), stack.top());
        prop_assert_eq!(stack.below_top(40).wrapping_add(40), stack.top());
        prop_assert!(at_first_frame(stack.first_esp()));
        prop_assert!(!at_first_frame(stack.first_esp().wrapping_add(4)));
    }

    #[test]
    fn the_pointer_table_follows_the_content(start in 0u32..0x1000_0000, data in 0u32..0x1000_0000, zero_fill: u32, shift in 0u32..5) {
        let word = 1u32 << shift;
        let template = Template { start, end: start.saturating_add(data), zero_fill };
        let content = u64::from(data).saturating_add(u64::from(zero_fill));
        let table = content.div_ceil(u64::from(word)).saturating_mul(u64::from(word));
        let plan = template.plan(word);
        let end = table.saturating_add(u64::from(word));
        prop_assert_eq!(plan.map(|plan| u64::from(plan.bytes)), u32::try_from(end).ok().map(u64::from));
        prop_assert!(plan.is_none_or(|plan| plan.data == data && u64::from(plan.table_at) == table));
        prop_assert!(plan.is_none_or(|plan| plan.table(start) == start.wrapping_add(plan.table_at)));
    }

    #[test]
    fn entries_are_evenly_spaced(index in 0u32..0x1000, width in 1u32..16, table: u32) {
        prop_assert_eq!(Entry { index, width }.address(table), table.wrapping_add(Entry { index, width }.offset()));
        let next = Entry { index: index.saturating_add(1), width };
        prop_assert_eq!(next.offset().saturating_sub(Entry { index, width }.offset()), width);
    }
}
