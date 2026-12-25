//! 部分文字列を探す規則の性質。平らな字と無視される字だけの列は、無視される字を除いた仲間の列を比べる小さなモデルと同じ。

use super::{Before, First, Letter, MarkGroup, Previous, Weight, begins, begins_alone, same};
use proptest::prelude::{Just, ProptestConfig, Strategy, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 単位 `unit` の字。仲間は大小をまとめた単位で、働きは単位で決まる。
fn folded(unit: u16, weight: Weight) -> Letter {
    Letter { code: unit, unit, class: unit | 0x20, weight, before: Before::Base(unit | 0x20) }
}

/// 同じ字の出やすい、平らな字と無視される字。
fn simple() -> impl Strategy<Value = Letter> {
    prop_oneof![prop::sample::select(vec![0x41u16, 0x61, 0x42, 0x62]).prop_map(|unit| folded(unit, Weight::Plain)), Just(folded(0xAD, Weight::Ignored))]
}

/// どの働きの字も。
fn letter() -> impl Strategy<Value = Letter> {
    let group = prop::sample::select(vec![MarkGroup::Long, MarkGroup::HalfLong, MarkGroup::Repeat, MarkGroup::Voiced, MarkGroup::Ditto, MarkGroup::Double, MarkGroup::Yi]);
    let weight = prop_oneof![Just(Weight::Plain), Just(Weight::Ignored), Just(Weight::Loose), group.prop_map(Weight::Mark)];
    let before = prop_oneof![Just(Before::Kana), (0u16..3).prop_map(Before::Base), Just(Before::Sign), Just(Before::Unmeasured)];
    (0u16..4, 0u16..4, 0u16..3, weight, before).prop_map(|(code, unit, class, weight, before)| Letter { code, unit, class, weight, before })
}

/// 前の様子。
fn previous() -> impl Strategy<Value = Previous> {
    prop_oneof![Just(Previous::Start), Just(Previous::Marked), Just(Previous::Letter(Before::Kana)), (0u16..3).prop_map(|class| Previous::Letter(Before::Base(class))), Just(Previous::Letter(Before::Sign)), Just(Previous::Letter(Before::Unmeasured))]
}

/// 無視される字を除いた仲間の列。
fn weighed(letters: &[Letter]) -> Vec<u16> {
    letters.iter().filter(|letter| letter.weight != Weight::Ignored).map(|letter| letter.class).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn simple_runs_match_the_filtered_classes(text in prop::collection::vec(simple(), 0..6), wanted in prop::collection::vec(simple(), 0..6), by_unit: bool) {
        let first = if by_unit { First::Unit } else { First::Class };
        let expected = match (text.first(), wanted.first()) {
            (Some(head), Some(sought)) => {
                let begun = if by_unit { head.code == sought.code } else { head.class == sought.class };
                begun && weighed(&text) == weighed(&wanted)
            }
            _ => true,
        };
        prop_assert_eq!(begins(&text, &wanted, first), Some(expected));
    }

    #[test]
    fn a_run_matches_itself(text in prop::collection::vec(letter(), 0..6), by_unit: bool) {
        let first = if by_unit { First::Unit } else { First::Class };
        prop_assert_eq!(begins(&text, &text, first), Some(true));
        let alone = begins_alone(&text, &text);
        prop_assert!(alone.same && !alone.sorted);
    }

    #[test]
    fn sameness_does_not_depend_on_the_order(previous in previous(), a in letter(), b in letter()) {
        prop_assert_eq!(same(previous, a, b), same(previous, b, a));
    }

    #[test]
    fn a_different_head_is_never_compared(head in letter(), sought in letter(), tail in prop::collection::vec(letter(), 0..4), more: u16) {
        let text: Vec<Letter> = std::iter::once(head).chain(tail.clone()).collect();
        let wanted: Vec<Letter> = std::iter::once(Letter { code: head.code.wrapping_add(more.max(1)), ..sought }).chain(tail).collect();
        prop_assert_eq!(begins(&text, &wanted, First::Unit), Some(false));
        let alone = begins_alone(&text, &wanted);
        prop_assert!(wanted.first().is_some_and(|first| first.code == head.code) || (!alone.same && !alone.sorted));
    }
}

#[test]
fn a_mark_without_a_letter_before_it_matches_only_a_mark() {
    let mark = |unit| folded(unit, Weight::Mark(MarkGroup::Long));
    let other = folded(0x41, Weight::Plain);
    assert_eq!(same(Previous::Start, mark(1), mark(2)), Some(true));
    assert_eq!(same(Previous::Start, mark(1), other), Some(false));
}
