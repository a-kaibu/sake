//! スクロールバーの範囲の規則の Kani の検証。

use super::{Arrows, How, LastError, Memory, Range, Ranges, Refusal, Scroll, Side, Trail, Wanted};

/// 任意のバー。
fn any_side() -> Side {
    if kani::any() { Side::Horizontal } else { Side::Vertical }
}

/// 任意の収めた範囲。
fn any_range() -> Range {
    let given = Range { min: kani::any(), max: kani::any(), page: kani::any(), pos: kani::any() };
    let fitted = given.fitted();
    kani::assume(fitted.is_some());
    fitted.unwrap_or(Range::DEFAULT)
}

/// 任意の覚え。
fn any_scroll() -> Scroll {
    let memory = match kani::any::<u8>() {
        0 => Memory::Absent,
        1 => Memory::Erased,
        _ => Memory::Held(Ranges { horizontal: any_range(), vertical: any_range() }),
    };
    let trail = match kani::any::<u8>() {
        0 => Trail::Clears,
        1 => Trail::Keeps,
        _ => Trail::Disabled,
    };
    let wanted = Wanted::default().with(Side::Horizontal, kani::any()).with(Side::Vertical, kani::any());
    Scroll { memory, trail, wanted, arrows: Arrows::default(), toggled: false }
}

/// バーの引数は 0 が横 (WS_HSCROLL 0x100000)、1 が縦 (WS_VSCROLL 0x200000)、他は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_side() {
    let bar: u32 = kani::any();
    match Side::of(bar) {
        Some(side) => assert!(bar < 2 && side.style() == 0x0010_0000 << bar),
        None => assert!(bar >= 2),
    }
}

/// 任意の範囲で、収めたページは長さまで、位置は範囲の中で、ページの全体が範囲に入る。渡された値が既に入っていれば変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_range_fits() {
    let given = Range { min: kani::any(), max: kani::any(), page: kani::any(), pos: kani::any() };
    let length = i64::from(given.max) - i64::from(given.min) + 1;
    match given.fitted() {
        None => assert!(length < 1 || length > i64::from(i32::MAX) + 1),
        Some(range) => {
            assert!((range.min, range.max) == (given.min, given.max));
            assert!(i64::from(range.page) == i64::from(given.page).min(length));
            let end = i64::from(range.max) - (i64::from(range.page) - 1).max(0);
            assert!(i64::from(range.pos) == i64::from(given.pos).clamp(i64::from(range.min), end));
            assert!(range.movable() == (range.max != range.min && i64::from(range.page) < length));
        }
    }
}

/// 任意の覚えと様式で、置いたバーだけの様式のビットが動かせるかになり、覚え・エラー・跡が測った規則のとおり。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_settles() {
    let scroll = any_scroll();
    let side = any_side();
    let range = any_range();
    let style: u32 = kani::any();
    let Ok(settled) = scroll.settle(How::Info, side, range, style) else {
        assert!(scroll.trail == Trail::Disabled);
        return;
    };
    let bit = side.style();
    let stays = scroll.wanted.get(side) && range == scroll.memory.shown().map_or(Range::DEFAULT, |ranges| ranges.get(side));
    let shown = if stays && range.movable() { style & bit != 0 } else { range.movable() };
    assert!((settled.style & bit != 0) == shown);
    assert!(settled.scroll.wanted.get(side) == (range.movable()));
    assert!((settled.style ^ style) & !bit == 0);
    let changed = settled.style != style;
    let seen = settled.style & 0x0030_0000 != 0;
    let other = match side {
        Side::Horizontal => Side::Vertical,
        Side::Vertical => Side::Horizontal,
    };
    let rest = scroll.memory.shown().map_or(Range::DEFAULT, |ranges| ranges.get(other));
    if range.movable() || rest.movable() {
        assert!(matches!(settled.scroll.memory, Memory::Held(ranges) if ranges.get(side) == range && ranges.get(other) == rest));
        let cleared = scroll.trail == Trail::Clears || (changed && !seen);
        assert!(settled.error == cleared.then_some(LastError::Success));
    } else {
        assert!(settled.scroll.memory == if changed { Memory::Erased } else { Memory::Absent });
        assert!(settled.error == Some(LastError::NoScrollBars));
    }
    let once = if range.movable() { 3 } else { 1 };
    assert!(settled.draws == if scroll.trail == Trail::Clears && (range.movable() || rest.movable()) { 2 * once } else { once });
    assert!((settled.scroll.trail == Trail::Keeps) == (changed || seen) && settled.scroll.trail != Trail::Disabled);
}

/// SIF_DISABLENOSCROLL は測った形だけを受け、置いたバーの範囲だけを替える。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_disabled() {
    let scroll = any_scroll();
    let side = any_side();
    let range = any_range();
    let style: u32 = kani::any();
    let measured = scroll.memory == Memory::Erased && scroll.trail == Trail::Keeps && style & 0x0030_0000 == 0 && !range.movable();
    match scroll.disable(side, range, style) {
        Ok(after) => {
            assert!(measured && after.trail == Trail::Disabled);
            assert!(after.memory.shown() == scroll.memory.shown().map(|ranges| ranges.with(side, range)));
        }
        Err(case) => assert!(!measured && case == Refusal::Disable),
    }
}

/// 位置だけの置き換えは、覚えが無ければ何もせず、捨てた後は拒み、有れば範囲とページともう一方のバーと跡を変えず、位置を範囲に収める。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_moves() {
    let scroll = any_scroll();
    let side = any_side();
    let pos: i32 = kani::any();
    let before = match scroll.memory {
        Memory::Held(before) => before,
        Memory::Absent => {
            assert!(scroll.moved(side, pos) == Ok(None));
            return;
        }
        Memory::Erased => {
            assert!(scroll.moved(side, pos) == Err(Refusal::PositionAfterErase));
            return;
        }
    };
    let Ok(Some((after, got))) = scroll.moved(side, pos) else { panic!("収めた範囲の位置は置ける") };
    let old = before.get(side);
    assert!(got >= old.min && got <= old.max);
    assert!(after.trail == scroll.trail);
    assert!(after.memory == Memory::Held(before.with(side, Range { min: old.min, max: old.max, page: old.page, pos: got })));
}

/// 枠を変えない置き方は、最小・最大・位置が 0 の範囲だけを、バーの様式も SIF_DISABLENOSCROLL の跡も無いウィンドウに置く。置いたバーは渡した範囲で、
/// もう一方は、子なら既定の範囲か動かせるままの前の範囲、子でなければ前の範囲。
#[kani::proof]
#[kani::unwind(1)]
fn user_scroll_set_empty() {
    let scroll = any_scroll();
    let side = any_side();
    let range = any_range();
    let style: u32 = kani::any();
    let child: bool = kani::any();
    let empty = (range.min, range.max, range.pos) == (0, 0, 0);
    let measured = empty && style & 0x0030_0000 == 0 && scroll.trail != Trail::Disabled;
    match scroll.quiet(side, range, style, child) {
        Ok(after) => {
            assert!(measured && after.trail == scroll.trail);
            let Memory::Held(ranges) = after.memory else { panic!("置いた範囲は覚える") };
            assert!(ranges.get(side) == range);
            let other = match side {
                Side::Horizontal => Side::Vertical,
                Side::Vertical => Side::Horizontal,
            };
            let before = scroll.memory.shown().map_or(Range::DEFAULT, |ranges| ranges.get(other));
            let kept = !child || before.movable();
            assert!(ranges.get(other) == if kept { before } else { Range::DEFAULT });
        }
        Err(case) => assert!(!measured && case == Refusal::OtherWindow),
    }
}

/// SCROLLINFO に書く欄: mask が尋ねる欄だけを、定まった位置に、範囲の値のまま書く。
#[kani::proof]
#[kani::unwind(7)]
fn user_scroll_info_asked() {
    let range = any_range();
    let mask: u32 = kani::any();
    for (at, value) in crate::scrollread::asked(range, mask).into_iter().flatten() {
        let (flag, held) = match at {
            8 => (0x1, range.min.cast_unsigned()),
            12 => (0x1, range.max.cast_unsigned()),
            16 => (0x2, range.page),
            20 => (0x4, range.pos.cast_unsigned()),
            _ => (0x10, range.pos.cast_unsigned()),
        };
        assert!(mask & flag != 0 && value == held);
    }
}
