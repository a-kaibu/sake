//! 文章の割り付けの、全ての組か全てのビット列についての性質。

use super::Hint;
use super::kinds::Kind;
use super::layout::Tabs;
use super::measure::{Room, Ruler};
use super::scripts::Script;
use super::spread::{Cell, inner, nearest, share};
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

/// 番号 1 から 5 だけに滑らかさがある。初めの文章が既定のときだけ、既定は ClearType。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_text_hints() {
    let value: u32 = kani::any();
    let given = Hint::given(value);
    assert!(given.is_some() == (1..=5).contains(&value));
    assert!(Hint::system(given) == if given.is_some() { Hint::Solid } else { Hint::Color });
}

/// 区切る字は開いている並びと違う種類だけで、区切った後の同じ字は区切らない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_text_scripts() {
    let (script, open): (Script, _) = (kani::any(), kani::any());
    match script.starts(open) {
        Some(kind) => assert!(kind != open && script == Script::Of(kind) && script.starts(kind).is_none()),
        None => assert!(script == Script::Neutral || script == Script::Of(open)),
    }
}

/// 除くのは始めと終わりの空白だけで、残る並びの両端は空白でない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_text_inner_cells() {
    let blank: [bool; 4] = kani::any();
    let cells = blank.map(|blank| Cell { nominal: 0, untracked: 0, step: 0, blank });
    let inside = inner(&cells);
    let outside = |at: usize| at < inside.start || at >= inside.end;
    for (at, blank) in blank.iter().enumerate() {
        assert!(*blank || !outside(at));
        if at == inside.start || at + 1 == inside.end {
            assert!(!blank || outside(at));
        }
    }
}

/// 均した分の和は全体で、どの分も商を挟む二つの整数のどちらか。丸めは商から半分より離れない。
#[kani::proof]
#[kani::unwind(4)]
fn gdiplus_text_even_shares() {
    let (total, count): (i8, u8) = (kani::any(), kani::any());
    kani::assume((1..=3).contains(&count));
    let (total, count) = (i64::from(total), i64::from(count));
    let off = nearest(total, count) * count - total;
    assert!(2 * off.abs() <= count);
    let mut sum = 0;
    for at in 0..count {
        let one = share(total, count, at);
        assert!((one * count - total).abs() < count);
        sum += one;
    }
    assert!(sum == total);
}
