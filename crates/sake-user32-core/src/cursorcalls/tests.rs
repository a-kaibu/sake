use proptest::prelude::*;
use sake_winapi::args::Bool32;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use super::*;

proptest! {
    #[test]
    fn the_count_is_the_answer(start in any::<i32>(), show in any::<u32>()) {
        let mut count = start;
        let answer = show_cursor(&mut count, (Bool32(show),));
        prop_assert_eq!(count, shown_after(start, show != 0));
        prop_assert_eq!(answer, Ok(Answer::new(count.cast_unsigned())));
    }

    #[test]
    fn the_current_cursor_is_answered(current in any::<Option<u32>>()) {
        let expected = match current {
            Some(cursor) => cursor,
            None => 0,
        };
        prop_assert_eq!(get_cursor(current, ()), Ok(Answer::new(expected)));
    }

    #[test]
    fn only_releasing_the_clip_answers(rect in any::<u32>()) {
        let answer = clip_cursor((), (Va::new(rect),));
        if rect == 0 {
            prop_assert_eq!(answer, Ok(Answer::new(TRUE)));
        } else {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        }
    }
}
