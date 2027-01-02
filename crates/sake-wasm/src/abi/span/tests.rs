use proptest::prelude::*;
use sake_guestmem::backing::Generation;

use super::{CALLEES_MOST, PAGES_MOST, Span, Spans, Watch};

/// `span` のバイトの一つが `addr` から `len` バイトに入るか (番地は 32 ビットで回る)。
fn model(span: Span, addr: u32, len: u32) -> bool {
    (0..span.bytes).any(|at| span.start.wrapping_add(at).wrapping_sub(addr) < len) || (0..len).any(|at| addr.wrapping_add(at).wrapping_sub(span.start) < span.bytes)
}

fn span() -> impl Strategy<Value = Span> {
    (prop_oneof![0u32..96, u32::MAX - 48..=u32::MAX], 0u32..24).prop_map(|(start, bytes)| Span { start, bytes })
}

proptest! {
    #[test]
    fn spans_overlap_exactly_where_any_of_them_does(first in span(), callees in prop::collection::vec(span(), 0..=CALLEES_MOST), addr in prop_oneof![0u32..128, u32::MAX - 64..=u32::MAX], len in 1u32..9) {
        let mut spans = Spans::one(first);
        for callee in &callees {
            spans = spans.with(*callee).unwrap();
        }
        let all: Vec<Span> = core::iter::once(first).chain(callees.iter().copied()).collect();
        prop_assert_eq!(spans.iter().collect::<Vec<_>>(), all.clone());
        let expected = all.iter().any(|span| model(*span, addr, len));
        prop_assert_eq!(spans.overlaps(addr, len), expected);
        prop_assert_eq!(spans.with(first).is_none(), callees.len() == CALLEES_MOST);
    }

    #[test]
    fn a_watch_changes_exactly_when_one_of_its_pages_does(count in 0usize..=PAGES_MOST + 2, written in 0u32..14) {
        let pages: Vec<u32> = (0..u32::try_from(count).unwrap()).collect();
        let held: Vec<(u32, Generation)> = pages.iter().map(|page| (*page, Generation::default())).collect();
        let watch = Watch::new(&held);
        prop_assert_eq!(watch.is_some(), (1..=PAGES_MOST).contains(&count));
        let Some(watch) = watch else { return Ok(()) };
        prop_assert_eq!(watch.pages().collect::<Vec<_>>(), pages.clone());
        prop_assert!(!watch.differs(|_| Generation::default()));
        let moved = |page| Generation { contents: u64::from(page == written), ..Generation::default() };
        prop_assert_eq!(watch.differs(moved), pages.contains(&written));
    }
}

/// 置き場はブロックごとに範囲と見張りを持つ。呼び出し先の分は別に確保し、欄には参照だけを置く。
#[test]
fn a_block_without_callees_keeps_no_room_for_them() {
    let reference = 2 * core::mem::size_of::<usize>();
    assert!(core::mem::size_of::<super::Spans>() <= core::mem::size_of::<super::Span>() + reference + core::mem::align_of::<usize>());
    assert!(core::mem::size_of::<super::Watch>() <= 2 * core::mem::size_of::<super::Held<sake_guestmem::Page>>() + reference + core::mem::align_of::<usize>());
}
