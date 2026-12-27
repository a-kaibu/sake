//! 置き方の試験。

use proptest::prelude::*;

use super::{Placed, edges, Height, margin, placeable};
use crate::shape::{SHAPED, ZERO_WIDTH};

#[test]
fn unmarked_runs_need_a_script_that_allows_them() {
    assert!(placeable(0, &[0, 0]));
    assert!(!placeable(1, &[0, 0]));
    assert!(placeable(1, &[0, SHAPED]));
}

/// 詰め幅は進みと和だけを替え、数の違う詰め幅は何も変えない。
#[test]
fn kerning_moves_steps_and_total() {
    let mut placed = Placed::default();
    assert!(placed.push([1, 10, 2], 0));
    assert!(placed.push([0, 12, -1], 0));
    assert!(!placed.kern(&[-2]));
    assert_eq!(placed.sides(), [24, 1, -1]);
    assert!(placed.kern(&[-2, 3]));
    assert_eq!((placed.steps(), placed.sides()), ([11, 14].as_slice(), [25, 1, -1]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_three_widths_add_up_to_the_advances(glyphs in proptest::collection::vec(((-50i32..50), (0i32..100), (-50i32..50), any::<bool>()), 0..12), height in 1i32..200) {
        let mut placed = Placed::default();
        let mut expected = Vec::new();
        for &(left, middle, right, hidden) in &glyphs {
            let mark = if hidden { ZERO_WIDTH } else { 0 };
            prop_assert!(placed.push([left, middle, right], mark));
            expected.push(if hidden { 0 } else { left.strict_add(middle).strict_add(right) });
        }
        prop_assert_eq!(placed.steps(), expected.as_slice());
        let [total, before, after] = placed.sides();
        prop_assert_eq!(total, expected.iter().sum::<i32>());
        prop_assert_eq!(before, glyphs.first().map_or(0, |glyph| glyph.0));
        prop_assert_eq!(after, glyphs.last().map_or(0, |glyph| glyph.2));
        let found = edges([total, before, after], height).expect("小さい幅");
        prop_assert_eq!(found[0], margin(before, Height(height)).expect("小さい幅"));
        prop_assert_eq!(found[2], margin(after, Height(height)).expect("小さい幅"));
        prop_assert_eq!(found.iter().sum::<i32>(), total);
    }

    #[test]
    fn kerning_adds_to_each_step_and_the_total(glyphs in proptest::collection::vec(((0i32..100), -50i32..50), 0..12)) {
        let mut placed = Placed::default();
        for &(width, _) in &glyphs {
            prop_assert!(placed.push([0, width, 0], 0));
        }
        let adds: Vec<i32> = glyphs.iter().map(|glyph| glyph.1).collect();
        prop_assert!(placed.kern(&adds));
        let expected: Vec<i32> = glyphs.iter().map(|&(width, add)| width.strict_add(add)).collect();
        prop_assert_eq!(placed.steps(), expected.as_slice());
        prop_assert_eq!(placed.sides()[0], expected.iter().sum::<i32>());
    }

    #[test]
    fn too_wide_a_glyph_changes_nothing(middle in 1i32..100) {
        let mut placed = Placed::default();
        prop_assert!(!placed.push([i32::MAX, middle, 0], 0));
        prop_assert_eq!(placed, Placed::default());
    }

    /// グリフにした印が一つでもあれば置け、無ければ種類だけで決まる。
    #[test]
    fn one_shaped_mark_is_enough(script in prop_oneof![0u16..200, any::<u16>()], marks in proptest::collection::vec(prop_oneof![Just(0x14u16), Just(0x54), Just(0x112), any::<u16>()], 0..6)) {
        let shaped = marks.iter().any(|mark| mark & SHAPED != 0);
        prop_assert_eq!(placeable(script, &marks), shaped || placeable(script, &[]));
        prop_assert!(script < 196 || placeable(script, &[]));
    }
}
