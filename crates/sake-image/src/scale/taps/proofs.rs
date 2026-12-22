//! 読む画素と整数の重さの Kani の証明。

use super::{Side, curve_taps, fraction, line_taps};

/// 線形と三次は、どの位置でも絵の中の画素だけを読み、重さの和が 1 になる。
#[kani::proof]
#[kani::unwind(9)]
fn taps_stay_inside_the_picture() {
    let (from, place): (u32, i64) = kani::any();
    kani::assume(from > 0);
    let side = Side { from, to: 1, start: 0, count: 1 };
    assert!(i64::from(fraction(place)) == place & 0xffff);
    let line = line_taps(side, place);
    assert!(line[0].weight + line[1].weight == 256 && line[1].weight >= 0 && line[2].weight == 0 && line[3].weight == 0);
    let curve = curve_taps(side, place);
    assert!(curve[0].weight + curve[1].weight + curve[2].weight + curve[3].weight == 0x1_0000);
    for tap in line.into_iter().chain(curve) {
        assert!(tap.at < from);
    }
}
