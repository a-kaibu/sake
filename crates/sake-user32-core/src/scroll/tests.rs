//! スクロールバーの規則の性質の試験。収め方は広い整数で素直に数えた値と比べ、呼び方の違いは互いに比べる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Arrows, How, LastError, Memory, Refusal, Range, Ranges, Scroll, Settled, Side, Trail, Wanted, WS_HSCROLL, WS_VSCROLL};

/// 端の値も混ぜた整数。
fn number() -> impl Strategy<Value = i32> {
    prop_oneof![any::<i32>(), -8i32..8, Just(i32::MIN), Just(i32::MAX), Just(-0x4000_0000), Just(0x3fff_ffff)]
}

/// 渡される範囲。
fn given() -> impl Strategy<Value = Range> {
    (number(), number(), prop_oneof![any::<u32>(), 0u32..10], number()).prop_map(|(min, max, page, pos)| Range { min, max, page, pos })
}

/// 収まる範囲。
fn range() -> impl Strategy<Value = Range> {
    given().prop_filter_map("収まらない", Range::fitted)
}

/// どちらかのバー。
fn side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Horizontal), Just(Side::Vertical)]
}

/// SIF_DISABLENOSCROLL の跡の無い覚え。
fn scroll() -> impl Strategy<Value = Scroll> {
    let memory = prop_oneof![
        Just(Memory::Absent),
        Just(Memory::Erased),
        (range(), range()).prop_map(|(horizontal, vertical)| Memory::Held(Ranges { horizontal, vertical })),
    ];
    (memory, prop_oneof![Just(Trail::Clears), Just(Trail::Keeps)], any::<bool>(), any::<bool>(), 0u32..4).prop_map(|(memory, trail, horizontal, vertical, disabled)| Scroll {
        memory,
        trail,
        wanted: Wanted::default().with(Side::Horizontal, horizontal).with(Side::Vertical, vertical),
        arrows: Arrows::default().with(Side::Vertical, disabled),
        toggled: false,
    })
}

/// 様式。
fn style() -> impl Strategy<Value = u32> {
    (any::<bool>(), any::<bool>()).prop_map(|(horizontal, vertical)| {
        (if horizontal { WS_HSCROLL } else { 0 }) | (if vertical { WS_VSCROLL } else { 0 })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 収めた値は、広い整数で素直に数えたものと同じ。収め直しても変わらない。
    #[test]
    fn fitting_matches_wide_arithmetic(given in given()) {
        let (min, max) = (i64::from(given.min), i64::from(given.max));
        let span = max.saturating_sub(min);
        match given.fitted() {
            None => prop_assert!(span < 0 || span > i64::from(i32::MAX)),
            Some(fitted) => {
                prop_assert!((0..=i64::from(i32::MAX)).contains(&span));
                let page = i64::from(given.page).min(span.saturating_add(1));
                let end = max.saturating_sub(page.saturating_sub(1).max(0));
                prop_assert_eq!(i64::from(fitted.page), page);
                prop_assert_eq!(i64::from(fitted.pos), i64::from(given.pos).clamp(min, end.max(min)));
                prop_assert_eq!(fitted.fitted(), Some(fitted));
            }
        }
    }

    /// 置けたなら、置いたバーは渡した範囲を読み返せて、もう一方は前のまま。覚えを捨てるのは SetScrollInfo だけで、位置だけなら様式は変わらない。
    #[test]
    fn placing_keeps_the_other_bar(
        scroll in scroll(), how in prop_oneof![Just(How::Info), Just(How::Range), Just(How::Position)],
        side in side(), range in range(), style in style(),
    ) {
        let other = match side {
            Side::Horizontal => Side::Vertical,
            Side::Vertical => Side::Horizontal,
        };
        let before = scroll.memory.shown().unwrap_or(Ranges::DEFAULT);
        prop_assert_eq!(scroll.memory.ranges(), before);
        match scroll.settle(how, side, range, style) {
            Err(_) => prop_assert!(how != How::Info && scroll.memory == Memory::Erased),
            Ok(settled) => {
                prop_assert_eq!((settled.style ^ style) & !side.style(), 0);
                if how == How::Position {
                    prop_assert_eq!(settled.style, style);
                }
                if let Memory::Held(after) = settled.scroll.memory {
                    prop_assert_eq!(after, before.with(side, range));
                    prop_assert_eq!(after.get(other), before.get(other));
                } else {
                    prop_assert!(how == How::Info && !range.movable() && !before.get(other).movable());
                }
            }
        }
    }

    /// 同じ範囲をもう一度置いても、様式は変わらず、覚えも変わらない。
    #[test]
    fn placing_twice_changes_nothing_more(
        scroll in scroll(), how in prop_oneof![Just(How::Range), Just(How::Position)], side in side(), range in range(), style in style(),
    ) {
        if let Ok(first) = scroll.settle(how, side, range, style) {
            let second = first.scroll.settle(how, side, range, first.style);
            prop_assert!(matches!(second, Ok(second) if second.style == first.style && second.scroll.memory == first.scroll.memory));
        }
    }

    /// 出し入れの決めは、バーごとに最後の値を読み返せて、もう一方は変わらない。
    #[test]
    fn an_upright_range_never_ends_before_it_starts(min in any::<i32>(), max in any::<i32>(), page in any::<u32>(), pos in any::<i32>()) {
        let found = Range { min, max, page, pos }.upright();
        prop_assert_eq!((found.min, found.max, found.page, found.pos), (min, max.max(min), page, pos));
    }

    #[test]
    fn wanting_remembers_each_bar(horizontal in any::<bool>(), vertical in any::<bool>(), side in side(), show in any::<bool>()) {
        let before = Wanted::default().with(Side::Horizontal, horizontal).with(Side::Vertical, vertical);
        let after = before.with(side, show);
        prop_assert_eq!(after.get(side), show);
        let other = match side {
            Side::Horizontal => Side::Vertical,
            Side::Vertical => Side::Horizontal,
        };
        prop_assert_eq!(after.get(other), before.get(other));
    }

    /// 矢印を使えなくする値は、バーごとに下の 2 ビットだけが効き、もう一方を変えない。順も入れ替えられる。
    #[test]
    fn disabling_arrows_keeps_the_other_bar(first in any::<u32>(), second in any::<u32>()) {
        let both = Arrows::default().with(Side::Horizontal, first).with(Side::Vertical, second);
        prop_assert_eq!(both, Arrows::default().with(Side::Vertical, second).with(Side::Horizontal, first));
        prop_assert_eq!(both, both.with(Side::Horizontal, first & 3));
    }

    /// ShowScrollBar は渡したバーの様式のビットだけを決め、覚えた範囲を変えない。
    #[test]
    fn showing_changes_only_that_bar(scroll in scroll(), side in side(), show in any::<bool>(), style in style()) {
        if let Ok((after, got)) = scroll.show(side, show, style) {
            prop_assert_eq!((got ^ style) & !side.style(), 0);
            prop_assert_eq!(got & side.style() != 0, show);
            prop_assert!(scroll.memory == Memory::Absent || after.memory == scroll.memory);
        }
    }

    /// 矢印を替えると範囲の覚えができて、替わらなければ何も起きない。最後のエラーと跡を変えるのは、使えなくする矢印があるときだけ。
    #[test]
    fn only_newly_disabled_arrows_leave_a_trail(scroll in scroll(), disabled in proptest::bool::weighted(0.1), horizontal in 0u32..4, vertical in 0u32..4, same in proptest::bool::weighted(0.1)) {
        let scroll = if disabled { Scroll { trail: Trail::Disabled, ..scroll } } else { scroll };
        let arrows = if same { scroll.arrows } else { Arrows::default().with(Side::Horizontal, horizontal).with(Side::Vertical, vertical) };
        let more = [1u8, 2, 4, 8].iter().any(|bit| arrows.bits & bit != 0 && scroll.arrows.bits & bit == 0);
        let expected = match (scroll.trail, scroll.memory) {
            (Trail::Disabled, _) => Err(Refusal::AfterDisable),
            (_, Memory::Erased) => Err(Refusal::AfterErase),
            _ if arrows == scroll.arrows => Ok(None),
            (trail, memory) => Ok(Some((
                Scroll { memory: Memory::Held(memory.shown().unwrap_or(Ranges::DEFAULT)), trail: if more { Trail::Keeps } else { trail }, wanted: scroll.wanted, arrows, toggled: true },
                (more && trail == Trail::Clears).then_some(LastError::Success),
            ))),
        };
        prop_assert_eq!(scroll.enable(arrows), expected);
    }
}

proptest! {
    #[test]
    fn the_bar_appears_only_when_its_style_is_new(before: u32, after: u32) {
        let settled = Settled { scroll: Scroll::default(), style: after, error: None, draws: 0 };
        let new = [Side::Horizontal, Side::Vertical].into_iter().any(|side| after & side.style() != 0 && before & side.style() == 0);
        prop_assert_eq!(settled.shows_new_bar(before), new);
    }
}
