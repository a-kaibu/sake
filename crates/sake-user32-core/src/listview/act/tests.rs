use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Act, Stuck, Table, Todo, advance, key_steps, phase_steps};
use crate::cases::User32Case;
use crate::listview::keys::{Phase, Pressed};
use crate::listview::notice::Note;
use crate::listview::rows::{Column, Row};

/// `count` 項目の一覧に段を進める。
fn run(count: usize, act: Act, answer: u32) -> (Option<Result<Vec<Todo>, Stuck>>, Vec<Row>, Vec<Column>) {
    let (mut rows, mut mark, mut top, mut columns, mut encoding) = (Row::blank(count), None, None, Vec::new(), Encoding::Ansi);
    let table = Table { rows: &mut rows, mark: &mut mark, top: &mut top, columns: &mut columns, encoding: &mut encoding, single: false, head: 7 };
    (advance(table, act, answer), rows, columns)
}

proptest! {
    #[test]
    fn deleting_everything_drops_the_last_item_first(count in 0usize..5, answer in 0u32..2) {
        let (cleared, rows, _) = run(count, Act::Cleared, answer);
        if answer == 0 {
            prop_assert_eq!(cleared, Some(Ok(vec![Todo::Then(Act::DropLast)])));
            prop_assert_eq!(rows.len(), count);
        } else {
            prop_assert_eq!(cleared, Some(Ok(Vec::new())));
            prop_assert!(rows.is_empty());
        }
        let (dropped, _, _) = run(count, Act::DropLast, 0);
        let expected = u32::try_from(count).ok().and_then(|count| count.checked_sub(1)).map(|last| {
            vec![Todo::Notify { note: Note::Deleting(last), answer: false }, Todo::Then(Act::Remove(last)), Todo::Then(Act::DropLast)]
        });
        prop_assert_eq!(dropped, Some(Ok(expected.into_iter().flatten().collect())));
    }

    #[test]
    fn a_refused_resize_stops(column in 0u32..3, width: u32, answer: u32) {
        let (got, _, _) = run(0, Act::Resize { column, width }, answer);
        if answer == 0 {
            prop_assert_eq!(got, Some(Ok(Vec::new())));
        } else {
            prop_assert_eq!(got, Some(Err(Stuck::Case(User32Case::NonDefaultAnswer))));
        }
    }

    #[test]
    fn a_key_remembers_the_mark_and_shows_last(mark in proptest::option::of(0u32..4), show in proptest::option::of(0u32..4), clears in 0usize..4) {
        let phases = vec![Phase::Clear; clears];
        let mut remembered = None;
        let todos = key_steps(&mut remembered, Pressed { mark, phases: phases.clone(), show });
        prop_assert_eq!(remembered, mark);
        let mut expected = phase_steps(phases);
        prop_assert_eq!(expected.len(), clears);
        expected.extend(show.map(|item| Todo::Then(Act::Show(item))));
        prop_assert_eq!(todos, expected);
    }
}
