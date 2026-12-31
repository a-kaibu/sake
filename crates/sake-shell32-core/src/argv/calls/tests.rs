//! 引数に分ける関数の性質。Windows との照合は guest/cmdargv.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;

use super::command_line_to_argv_w;
use crate::shell::testing::{Alone, OUT, PROGRAM, TEXT};

/// 番地の表 `base` の引数。
fn arguments(state: &mut Alone, base: u32) -> Vec<String> {
    let count = state.number(OUT);
    (0..count).map(|index| state.number(base.checked_add(index.checked_mul(4).unwrap()).unwrap())).collect::<Vec<u32>>().into_iter().map(|at| state.wide(at)).collect()
}

proptest! {
    #[test]
    fn plain_words_come_back_in_one_block(words in prop::collection::vec("[a-z]{1,6}", 0..6)) {
        let mut state = Alone::new(Word::Narrow);
        let line = state.put_wide(TEXT, &words.join(" "));
        let answer = command_line_to_argv_w(&mut state, (line, Va::new(OUT))).unwrap();
        prop_assert_eq!(answer.error, Some(WinError::SUCCESS));
        let expected = if words.is_empty() { vec![String::from(PROGRAM)] } else { words };
        prop_assert_eq!(arguments(&mut state, answer.value), expected);
        prop_assert_eq!(state.held(), 1);
    }
}

#[test]
fn no_place_for_the_count_is_an_invalid_parameter() {
    let mut state = Alone::new(Word::Narrow);
    assert_eq!(command_line_to_argv_w(&mut state, (Va::new(TEXT), Va::new(0))), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    assert_eq!(state.held(), 0);
}
