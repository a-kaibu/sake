//! 状態の塊の性質。でたらめに据えた装置で作り、装置を変えてから当て、戻る状態と戻らない状態を確かめる。

use crate::d3d8::block::Series;
use super::{Block, lowest_free};
use crate::d3d8::state::tests::{PLAIN, change, steps};
use crate::d3d8::state::{Key, State, Values};
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::{BTreeMap, BTreeSet};

/// 塊 `block` を装置の状態 `state` に当てる。
fn apply(state: &mut State, block: &Block) {
    for (key, words) in block.applied(state) {
        let _before = state.put(key, words);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 種類で作った塊を当てると、覆う状態が作った時の値へ戻り、覆わない状態は変わらない。作った時に無かった光は残る。
    #[test]
    fn applying_brings_back_what_was_captured(kind in 0..5u32, unrelated in steps(), first in steps(), later in steps(), again: bool) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, if again { &unrelated } else { &first });
        let mut block = Block::new(kind, &state);
        if again {
            change(&mut state, &first);
            block.values = block.captured(&state);
        }
        let old = state.clone();
        change(&mut state, &later);
        let before = state.clone();
        apply(&mut state, &block);
        let every: BTreeSet<Key> = [&old, &before, &state].into_iter().flat_map(|state| state.values.keys()).copied().collect();
        for key in every {
            let source = if key.covered(kind) && old.value(key).is_some() { &old } else { &before };
            prop_assert_eq!(state.value(key), source.value(key), "{:?}", key);
        }
    }

    /// 記録した塊は、触った状態だけを戻す。取り直すと、その状態の今の値を覚える。
    #[test]
    fn a_recorded_block_touches_only_what_was_recorded(first in steps(), touched in steps(), later in steps()) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &first);
        state.recording = Some(Values::new());
        change(&mut state, &touched);
        let mut block = Block::recorded(state.recording.take().expect("記録していた"));
        prop_assert_eq!(block.values.keys().copied().collect::<BTreeSet<Key>>(), touched.iter().map(|(key, _)| *key).collect());
        for (key, words) in &block.values {
            prop_assert_eq!(touched.iter().rfind(|(set, _)| set == key).map(|(_, words)| words), Some(words));
        }

        let captured = block.captured(&state);
        for key in block.values.keys() {
            prop_assert_eq!(captured.get(key).map(Vec::as_slice), state.value(*key), "{:?} を取り直していない", key);
        }
        prop_assert!(captured.keys().all(|key| block.values.contains_key(key)));

        block.values = captured;
        change(&mut state, &later);
        let before = state.clone();
        apply(&mut state, &block);
        for key in before.values.keys().chain(state.values.keys()) {
            prop_assert_eq!(state.values.get(key), block.values.get(key).or_else(|| before.values.get(key)), "{:?}", key);
        }
    }

    /// 保存した塊は、同じ値を据える。
    #[test]
    fn a_saved_block_applies_the_same_values(kind in 0..4u32, first in steps(), later in steps()) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &first);
        let block = Block::new(kind, &state);
        let opened: Block = sake_save::read(&sake_save::write(&block)).expect("書いた塊を読める");
        prop_assert_eq!(opened.kind(), Some(kind));
        change(&mut state, &later);
        prop_assert_eq!(opened.applied(&state), block.applied(&state));
    }

    /// 配る番号は、空いているうちで最も小さい。
    #[test]
    fn a_number_is_the_lowest_free_one(used in proptest::collection::btree_set(0..40u32, 0..40), first in 0..4u32, step in 1..3u32) {
        let table: BTreeMap<u32, u32> = used.iter().map(|number| (*number, 0)).collect();
        let found = lowest_free(&table, Series { first, step }).expect("40 より後ろは空いている");
        let mut candidates = (first..).step_by(usize::try_from(step).expect("小さい数"));
        prop_assert_eq!(candidates.find(|number| !used.contains(number)), Some(found));
    }

    /// 番号が尽きれば配らない。
    #[test]
    fn numbers_run_out_at_the_end(step in any::<u32>()) {
        prop_assert_eq!(lowest_free(&BTreeMap::from([(u32::MAX, 0)]), Series { first: u32::MAX, step: step.max(1) }), None);
    }
}
