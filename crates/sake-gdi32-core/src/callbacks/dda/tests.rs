use proptest::prelude::*;

use super::*;

fn end() -> impl Strategy<Value = (i32, i32)> {
    (-40..40_i32, -40..40_i32)
}

proptest! {
    /// 始点から始まり、一歩ごとに両方向とも 1 以下で終点へ近づく。
    #[test]
    fn each_step_is_one_pixel(from in end(), to in end()) {
        let line = Dda { from, to };
        let mut last = Point { x: from.0, y: from.1 };
        for index in 0..count(line) {
            let at = point(line, index).expect("画素");
            prop_assert!(at.x.abs_diff(last.x) <= 1 && at.y.abs_diff(last.y) <= 1);
            prop_assert!(index == 0 || at != last);
            last = at;
        }
        prop_assert_eq!(point(line, count(line)), None);
        prop_assert!(count(line) == 0 || (last.x.abs_diff(to.0) <= 1 && last.y.abs_diff(to.1) <= 1));
    }

    /// 全部の画素を順に呼び戻して TRUE。
    #[test]
    fn the_operation_calls_once_per_pixel(from in end(), to in end(), answer in any::<u32>()) {
        let args = (Coord(from.0), Coord(from.1), Coord(to.0), Coord(to.1), Va::new(1), Param(7));
        let mut step = LineDda::start((), args).expect("始まる");
        let mut calls = 0_u32;
        let done = loop {
            match step {
                Step::Ask(call, walk) => {
                    prop_assert_eq!(call.data, 7);
                    calls = calls.saturating_add(1);
                    step = LineDda::resume((), walk, answer).expect("続く");
                }
                Step::Done(done) => break done,
            }
        };
        prop_assert_eq!(calls, count(Dda { from, to }));
        prop_assert_eq!(done.value, TRUE);
    }
}
