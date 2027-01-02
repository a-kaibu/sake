use proptest::prelude::*;

use super::HintRect;

fn part() -> impl Strategy<Value = i32> {
    prop_oneof![-6..30_i32, Just(i32::MIN), Just(i32::MAX)]
}

proptest! {
    #[test]
    fn a_hint_covers_its_part_of_the_window(x in part(), y in part(), width in part(), height in part(), window in [0..20_u32, 0..20_u32].prop_map(sake_geom::Size::from)) {
        let covered = HintRect { x, y, width, height }.covered(window);
        let inside = |at: u32, start: i32, length: i32| {
            let at = i64::from(at);
            at >= i64::from(start) && at < i64::from(start).saturating_add(i64::from(length))
        };
        for column in 0..window.width {
            for row in 0..window.height {
                let slow = inside(column, x, width) && inside(row, y, height);
                let fast = covered.as_ref().is_some_and(|covered| covered.columns.contains(&column) && covered.rows.contains(&row));
                prop_assert_eq!(fast, slow);
            }
        }
        if let Some(covered) = covered {
            prop_assert!(covered.columns.end <= window.width && covered.rows.end <= window.height);
        }
    }
}
