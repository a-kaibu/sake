use proptest::prelude::*;

use super::{Filter, Stretch};
use crate::geom::Size;

/// 赤が `reds` の 1 行を幅 `to` に伸ばした赤。
fn stretched(reds: &[u8], to: u32, filter: Filter) -> Vec<u8> {
    let from = Size { width: u32::try_from(reds.len()).expect("幅"), height: 1 };
    let stretch = Stretch { from, to: Size { width: to, height: 1 }, filter };
    let row: Vec<u8> = reds.iter().flat_map(|&red| [red, 0, 0, 0]).collect();
    stretch.apply(&row).iter().step_by(4).copied().collect()
}

#[test]
fn the_rows_match_the_measured_windows() {
    // 実機の 4 画素 (0, 97, 194, 35) を 10 と 16 に伸ばした行。
    let reds = [0, 97, 194, 35];
    assert_eq!(stretched(&reds, 10, Filter::Nearest), [0, 0, 97, 97, 97, 194, 194, 35, 35, 35]);
    assert_eq!(stretched(&reds, 16, Filter::Linear).get(..6), Some([0, 0, 12, 36, 61, 85].as_slice()));
}

proptest! {
    #[test]
    fn every_pixel_comes_from_the_source(width in 1u32..9, height in 1u32..9, wide in 1u32..17, high in 1u32..17, linear in any::<bool>(), value in any::<u8>()) {
        let from = Size { width, height };
        let filter = if linear { Filter::Linear } else { Filter::Nearest };
        let stretch = Stretch { from, to: Size { width: wide, height: high }, filter };
        let same = Stretch { from, to: from, filter };
        let shown = stretch.apply(&vec![value; same.bytes()]);
        prop_assert_eq!(shown.len(), stretch.bytes());
        // 一色の面はどう伸ばしても同じ色。
        prop_assert!(shown.iter().all(|&byte| byte == value));
        let ramp: Vec<u8> = (0..same.bytes()).map(|at| u8::try_from(at % 251).expect("0 から 250")).collect();
        prop_assert_eq!(same.apply(&ramp), ramp);
    }
}
