use sake_geom::Span;
use proptest::prelude::*;

use super::{AllocKind, GRANULE, Kind, MEM_COMMIT, MEM_RESERVE, MEM_TOP_DOWN, MEM_WRITE_WATCH, Refused, Side, alloc_kind, placed, top_of_gap};
use crate::memory::pages::PAGE;

fn number() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), 0u32..0x4_0000, (0u32..0x4_0000).prop_map(|below| u32::MAX.saturating_sub(below))]
}

#[test]
fn alloc_kinds_accept_only_reserve_and_commit() {
    assert_eq!(alloc_kind(MEM_RESERVE), Kind::Valid(AllocKind::Reserve, Side::Low));
    assert_eq!(alloc_kind(MEM_COMMIT), Kind::Valid(AllocKind::Commit, Side::Low));
    assert_eq!(alloc_kind(MEM_COMMIT | MEM_RESERVE), Kind::Valid(AllocKind::ReserveCommit, Side::Low));
    assert_eq!(alloc_kind(0), Kind::Invalid);
    assert_eq!(alloc_kind(0x8000), Kind::Invalid);
    assert_eq!(alloc_kind(MEM_COMMIT | MEM_TOP_DOWN), Kind::Valid(AllocKind::Commit, Side::High));
    assert_eq!(alloc_kind(MEM_TOP_DOWN), Kind::Invalid);
    assert_eq!(alloc_kind(MEM_RESERVE | MEM_WRITE_WATCH), Kind::Special);
}

/// 空きの端と長さ。粒度の境そのものを多く引く。
fn edge() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..0x10_0000, (0u32..16).prop_map(|index| index.saturating_mul(GRANULE))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_gap_answer_is_the_highest_granule_that_fits(start in edge(), gap in edge(), len in edge()) {
        let end = start.saturating_add(gap);
        let highest = (0..=end).step_by(sake_num::host_len(GRANULE)).filter(|&base| base >= start && u64::from(base).saturating_add(u64::from(len)) <= u64::from(end)).max();
        prop_assert_eq!(top_of_gap(&(start..end), len), highest);
    }

    #[test]
    fn only_reserve_commit_and_top_down_are_accepted(value in prop_oneof![any::<u32>(), (0u32..8, 0u32..2).prop_map(|(low, top)| low.saturating_mul(0x1000).saturating_add(top)), (0u32..8).prop_map(|low| low.saturating_mul(0x1000) | MEM_TOP_DOWN)]) {
        let plain = value & !MEM_TOP_DOWN;
        let kinds = [(MEM_RESERVE, AllocKind::Reserve), (MEM_COMMIT, AllocKind::Commit), (MEM_COMMIT | MEM_RESERVE, AllocKind::ReserveCommit)];
        let side = if value == plain { Side::Low } else { Side::High };
        let expected = kinds.into_iter().find(|&(bits, _)| bits == plain).map(|(_, kind)| Kind::Valid(kind, side));
        match alloc_kind(value) {
            answer @ Kind::Valid(..) => prop_assert_eq!(Some(answer), expected),
            Kind::Invalid | Kind::Special => prop_assert_eq!(expected, None),
        }
    }

    #[test]
    fn placed_covers_what_was_asked(addr in number(), size in 1u32..0x4_0000, near in 0u32..4, far in proptest::option::of(number())) {
        // 最後の番地は、終わりのすぐ周りも引く。
        let last = far.unwrap_or_else(|| addr.saturating_add(size).saturating_add(PAGE).saturating_sub(addr.saturating_add(size) % PAGE).saturating_sub(near));
        let past = u64::from(addr).saturating_add(u64::from(size));
        let end = past.div_ceil(u64::from(PAGE)).saturating_mul(u64::from(PAGE));
        match placed(Span { start: addr, len: size }, last) {
            Ok(Span { start: base, len }) => {
                prop_assert_eq!((base % GRANULE, base <= addr, addr.saturating_sub(base) < GRANULE), (0, true, true));
                prop_assert_eq!(u64::from(base).saturating_add(u64::from(len)), end);
                prop_assert!(end.saturating_sub(1) <= u64::from(last));
            }
            Err(Refused::Wraps) => prop_assert!(end > u64::from(u32::MAX)),
            Err(Refused::Outside) => prop_assert!(end.saturating_sub(1) > u64::from(last)),
        }
    }
}
