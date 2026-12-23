//! 読む画素と整数の重さの Kani の証明。

use super::{Side, areas, curve_taps, fraction, line_taps};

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

/// 一辺が 63 までの全ての辺で: 出力の画素に写る範囲の初めと終わりは、出力の画素の左右の端を含む画素で、絵の中にある。
#[kani::proof]
#[kani::unwind(2)]
fn areas_cover_the_output_pixel() {
    let (from, to, at): (u32, u32, u32) = kani::any();
    kani::assume(from > 0 && from < 64 && at < to && to < 64);
    let (first, last) = areas(Side { from, to, start: 0, count: to }, at);
    assert!(first <= last && last < from);
    assert!(first * to <= at * from && at * from < (first + 1) * to);
    assert!(last * to < (at + 1) * from && (at + 1) * from <= (last + 1) * to);
}
