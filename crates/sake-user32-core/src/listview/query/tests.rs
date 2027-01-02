use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Query, Table, answer};
use crate::cases::User32Case;
use crate::listview::rows::{Column, Row};

fn rows(states: &[u32]) -> Vec<Row> {
    states.iter().map(|&state| Row { cells: Vec::new(), state, param: 0, image: 0 }).collect()
}

fn ask(columns: &[Column], rows: &[Row], mark: &mut Option<u32>, message: u32, wparam: u32, lparam: u32) -> Option<Result<u32, User32Case>> {
    let mut encoding = Encoding::Ansi;
    answer(Table { columns, rows, mark, encoding: &mut encoding }, Query { message, wparam, lparam })
}

proptest! {
    #[test]
    fn counts_match_the_rows(states in proptest::collection::vec(0u32..4, 0..8)) {
        let rows = rows(&states);
        let length = u32::try_from(states.len()).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(ask(&[], &rows, &mut None, 0x1004, 0, 0), Some(Ok(length)));
        let selected = u32::try_from(states.iter().filter(|state| **state & 2 != 0).count()).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(ask(&[], &rows, &mut None, 0x1032, 0, 0), Some(Ok(selected)));
    }

    #[test]
    fn a_mark_is_answered_and_replaced(count in 1usize..8, at in 0u32..16) {
        let rows = rows(&vec![0; count]);
        let mut mark = None;
        prop_assert_eq!(ask(&[], &rows, &mut mark, 0x1043, 0, at), Some(Ok(u32::MAX)));
        let kept = usize::try_from(at).is_ok_and(|at| at < count);
        prop_assert_eq!(mark, kept.then_some(at));
        let before = if kept { at } else { u32::MAX };
        prop_assert_eq!(ask(&[], &rows, &mut mark, 0x1043, 0, u32::MAX), Some(Ok(before)));
        prop_assert_eq!(mark, None);
    }

    #[test]
    fn a_width_past_the_end_is_the_last(widths in proptest::collection::vec(1u32..500, 1..5), past in 5u32..100) {
        let columns: Vec<Column> = widths.iter().map(|&width| Column { text: Vec::new(), width, format: 0, subitem: 0 }).collect();
        prop_assert_eq!(ask(&columns, &[], &mut None, 0x101D, past, 0), Some(Ok(*widths.last().ok_or_else(|| TestCaseError::fail("列が無い"))?)));
        prop_assert_eq!(ask(&[], &[], &mut None, 0x101D, 0, 0), Some(Err(User32Case::ListItemForm)));
        prop_assert_eq!(ask(&columns, &[], &mut None, 0x9999, 0, 0), None);
    }
}
