//! 矢じりを写せるかの規則を Windows 実機の格子 (guest/gdipcap.golden) と照らす。

use crate::arithmetic::Arithmetic;
use crate::Point;
use super::{Arrow, Cap};
use sake_vector::real::Real;

const GOLDEN: &str = include_str!("../../../../guest/gdipcap.golden");

/// ゲストの copies の MIDDLES。
const MIDDLES: [u32; 6] = [0, 0x3f80_0000, 0xbf80_0000, 0x4040_0000, 0x3f7f_fffe, 0x7fc0_0000];

fn real(text: &str) -> Real {
    Real::from_bits(u32::from_str_radix(text, 16).unwrap())
}

#[test]
fn the_arrow_copies_match_the_windows_grid() {
    let mut rows = 0;
    for line in GOLDEN.lines().filter_map(|line| line.strip_prefix("arrow.clones ")) {
        let (sizes, statuses) = line.split_once('=').unwrap();
        let [height, width, filled] = sizes.split(' ').collect::<Vec<_>>().try_into().unwrap();
        let (height, width, filled) = (real(height), real(width), u32::from(filled == "filled"));
        let copied = MIDDLES.map(|middle| {
            let cap = Cap::arrow(Arrow { height, width, middle: Real::from_bits(middle), filled }, Arithmetic::Nearest);
            if cap.copied(Arithmetic::Nearest) == Some(cap) { '0' } else { '6' }
        });
        assert_eq!(copied.iter().collect::<String>(), statuses, "{line}");
        rows += 1;
    }
    assert_eq!(rows, 9 * 8 * 2);
}

proptest::proptest! {
    #[test]
    fn only_a_plain_filled_arrow_is_a_head(filled in 0_u32..3, middle in -2_i32..3, scale in 1_i32..3) {
        let arrow = Arrow { height: Real::from_int(3), width: Real::from_int(3), middle: Real::from_int(middle), filled };
        let mut cap = Cap::arrow(arrow, Arithmetic::Nearest);
        cap.scale = Real::from_int(scale);
        proptest::prop_assert_eq!(cap.head(), (filled != 0 && middle == 0 && scale == 1).then_some(arrow));
    }

    #[test]
    fn a_head_ends_at_the_tip(x in -50_i32..50, y in -50_i32..50, width in 1_i32..8) {
        let tip = Point { x: Real::from_int(x), y: Real::from_int(y) };
        let arrow = Arrow { height: Real::from_int(3), width: Real::from_int(3), middle: Real::ZERO, filled: 1 };
        let from = Point { x: Real::ZERO, y: Real::ZERO };
        let head = super::head::headed(arrow, Real::from_int(width), [from, tip]);
        proptest::prop_assert_eq!(head.is_some(), x != 0 || y != 0);
        if let Some(([corner, ..], _)) = head {
            proptest::prop_assert_eq!(corner, tip);
        }
    }
}
