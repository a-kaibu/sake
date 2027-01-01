use super::{Span, floats, from_first, whole_or_each};

fn span(start: u32, count: u32) -> Span {
    Span { start, count, words: (0..count).map(|number| start.saturating_add(number)).collect() }
}

fn starts(spans: &[Span]) -> Vec<(u32, u32)> {
    spans.iter().map(|span| (span.start, span.count)).collect()
}

#[test]
fn floats_join_when_nothing_separates_them() {
    let constants = |list: &[(u32, u32)]| list.iter().map(|&(start, count)| span(start, count)).collect::<Vec<_>>();
    assert_eq!(starts(&floats(None, constants(&[(2, 1), (0, 2)]))), [(0, 3)]);
    assert_eq!(starts(&floats(None, constants(&[(0, 1), (3, 1)]))), [(0, 1), (3, 1)]);
    assert_eq!(starts(&floats(Some(span(1, 2)), constants(&[(0, 1), (3, 1)]))), [(0, 4)]);
    assert_eq!(starts(&floats(Some(span(6, 1)), constants(&[(0, 4)]))), [(6, 1), (0, 4)]);
    assert_eq!(starts(&floats(Some(span(2, 1)), constants(&[(0, 1), (1, 1), (5, 1)]))), [(2, 1), (0, 1), (1, 1), (5, 1)]);
    assert!(whole_or_each(Vec::new()).is_empty());
}

#[test]
fn validating_joins_only_a_run_from_the_first_register() {
    assert_eq!(starts(&from_first(vec![span(1, 1), span(0, 1)])), [(0, 2)]);
    assert_eq!(starts(&from_first(vec![span(2, 1), span(1, 1)])), [(1, 1), (2, 1)]);
    assert_eq!(starts(&from_first(vec![span(0, 1), span(3, 1)])), [(0, 1), (3, 1)]);
    assert!(from_first(Vec::new()).is_empty());
}

proptest::proptest! {
    #[test]
    fn every_register_goes_out_once(starts in proptest::collection::btree_set(0_u32..40, 0..8), first in 40_u32..48) {
        let constants: Vec<Span> = starts.iter().map(|&start| span(start, 1)).collect();
        let sent: Vec<u32> = floats(Some(span(first, 2)), constants).iter().flat_map(|one| one.words.clone()).collect();
        let mut wanted: Vec<u32> = starts.iter().copied().chain([first, first.saturating_add(1)]).collect();
        let mut got = sent;
        got.sort_unstable();
        wanted.sort_unstable();
        proptest::prop_assert_eq!(got, wanted);
    }
}
