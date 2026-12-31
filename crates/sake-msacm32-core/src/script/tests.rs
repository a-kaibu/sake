use sake_winapi::word::Word;
use proptest::prelude::*;

use super::{Answer, Param, Script, Shown, Stop, Values, Want, Whom, block, with_word, word};

fn whom() -> Whom {
    Whom { procedure: 1, module: 2, owner: 3, instance: 4, width: Word::Narrow }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_replayed_answers_come_in_order(values in prop::collection::vec(any::<u32>(), 0..4), words in prop::collection::vec(any::<u32>(), 0..4), size in 0..40_usize, at in 0..6_usize) {
        let past: Vec<Answer> = values.iter().map(|&value| Answer { value, block: value.to_le_bytes().to_vec() }).collect();
        let mut script = Script::new(&past);
        let mut answers = past.iter();
        let sent = |first, second| Stop::Want(Want::Send { whom: whom(), message: 7, first, second });
        let told = script.tell(whom(), 7, Values { first: 8, second: 9 });
        prop_assert_eq!(told, answers.next().map(|answer| answer.value).ok_or_else(|| sent(Param::Value(8), Param::Value(9))));
        let made = block(&words, size);
        prop_assert!(made.len() >= size && made.len() >= words.len().saturating_mul(4));
        for (index, value) in words.iter().enumerate() {
            prop_assert_eq!(word(&made, index), *value);
        }
        let shown = script.show(whom(), 7, Shown { block: made.clone(), second: 9 });
        prop_assert_eq!(shown, answers.next().cloned().ok_or_else(|| sent(Param::Block(made.clone()), Param::Value(9))));
        let stored = script.store(5, &words);
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(stored, answers.next().map(|_| ()).ok_or(Stop::Want(Want::Store { at: 5, bytes })));
        let changed = with_word(made.clone(), at, 6);
        prop_assert_eq!(changed.len(), made.len());
        prop_assert_eq!(word(&changed, at), if at < made.len() / 4 { 6 } else { 0 });
    }
}
