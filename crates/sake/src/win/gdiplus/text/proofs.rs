//! 文章の割り付けの、全ての組か全てのビット列についての性質。

use super::kinds::Kind;
use super::layout::Tabs;
use super::measure::{Room, Ruler};
use crate::win::gdiplus::font::cells::Cells;
use crate::win::real::Real;

/// 開く括弧と改行しない空白の後ろでは、どの種類の前でも、空白があっても折り返さない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_text_breaks() {
    let (before, after, spaced): (Kind, Kind, bool) = (kani::any(), kani::any(), kani::any());
    if matches!(before, Kind::Opening | Kind::Glue) {
        assert!(!before.splits(after, spaced));
    }
}

/// タブは必ず前へ進み、位置が尽きるまでは並びのどれかに止まる。
#[kani::proof]
#[kani::unwind(4)]
fn gdiplus_text_tabs() {
    let stops: [u8; 2] = kani::any();
    let (at, last): (u8, u8) = (kani::any(), kani::any());
    let at = i64::from(at);
    let tabs = Tabs { stops: stops.map(i64::from).to_vec(), last: i64::from(last) };
    let next = tabs.after(at);
    assert!(next > at);
    if stops.iter().any(|stop| i64::from(*stop) > at) {
        assert!(stops.iter().any(|stop| i64::from(*stop) == next));
    } else if last != 0 {
        assert!(next % i64::from(last) == 0 && next - at <= i64::from(last));
    }
}

/// 幅の上限は 0 以上で、負の幅は限らないことにならない (0 に丸まる幅の他)。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_text_rooms() {
    let cells = Cells { em: 2048, ascent: kani::any(), descent: kani::any(), line: kani::any() };
    let ruler = Ruler { size: Real::from_bits(0x4500_0000), cells, typographic: kani::any() };
    let width = Real::from_bits(kani::any());
    match ruler.room(width) {
        Room::Free => assert!(!width.below(Real::ZERO) || ruler.gridded(width) == 0),
        Room::Of(limit) => assert!(limit >= 0 && Real::ZERO.below(width)),
        Room::Nothing => assert!(width.below(Real::ZERO)),
    }
}
