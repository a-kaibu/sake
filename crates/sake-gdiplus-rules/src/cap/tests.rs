//! 矢じりを写せるかの規則を Windows 実機の格子 (guest/gdipcap.golden) と照らす。

use crate::arithmetic::Arithmetic;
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
