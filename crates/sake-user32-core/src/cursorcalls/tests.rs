use proptest::prelude::*;
use sake_geom::Point;
use sake_winapi::args::Bool32;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::*;
use crate::testing::{guest_of, memory_at};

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
    /// 見えるカーソルと位置を書き、大きさの違う構造体は何も書かない。
    #[test]
    fn the_cursor_is_told(x in any::<i32>(), count in any::<i32>(), cursor in any::<u32>(), size in prop_oneof![Just(20_u32), any::<u32>()]) {
        let mut memory = memory_at(0x0001_0000, &[size]);
        let view = Info { at: Point { x, y: 7 }, under: Some(Shown { count, current: Some(cursor) }), guest: guest_of(&mut memory) };
        let answer = get_cursor_info(view, (Va::new(0x0001_0000),));
        let word = |at: u32| u32::from_le_bytes([0, 1, 2, 3].map(|byte| memory.get(&0x0001_0000_u32.wrapping_add(at).wrapping_add(byte)).copied().unwrap_or(0)));
        if size == 20 {
            prop_assert!(answer == Ok(Answer::new(TRUE)));
            let shown = if count < 0 { (0, 0) } else { (1, cursor) };
            prop_assert!((word(0), (word(4), word(8)), word(12), word(16)) == (0, shown, x.cast_unsigned(), 7));
        } else {
            prop_assert!(answer == Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
            prop_assert!(word(0) == size);
        }
    }
}
