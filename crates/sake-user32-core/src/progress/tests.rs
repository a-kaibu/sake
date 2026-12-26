//! 進み具合の棒の、任意の値と任意のメッセージの並びで成り立つ性質の試験。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Bar, Flow, LIGHT_SPAN, Limits, Redraw, inside, light_ends, packed, share, unpacked};

/// 棒に届くもの。
#[derive(Clone, Copy, Debug)]
enum Arrival {
    Position(i32),
    Range(Limits, bool),
    Tick(u32),
    Rest,
    Paint(i32),
}

fn arrival() -> impl Strategy<Value = Arrival> {
    prop_oneof![
        (-200i32..300).prop_map(Arrival::Position),
        (-100i32..100, -100i32..300, any::<bool>()).prop_map(|(low, high, visible)| Arrival::Range(Limits { low, high }, visible)),
        (0u32..800).prop_map(Arrival::Tick),
        Just(Arrival::Rest),
        (0i32..600).prop_map(Arrival::Paint),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順で何が届いても、棒の位置は範囲の中に収まり、伸びているか光っている棒は動かすタイマーを持つ。
    #[test]
    fn any_arrivals_keep_the_bar_inside(arrivals in proptest::collection::vec(arrival(), 0..60)) {
        let mut bar = Bar::NEW;
        let mut now = 0u32;
        for arrival in arrivals {
            bar = match arrival {
                Arrival::Position(pos) => bar.moved(pos, now).0,
                Arrival::Range(limits, visible) => bar.ranged(limits, visible).map_or(bar, |(after, redraw)| {
                    assert_eq!(redraw, Redraw::Now);
                    after
                }),
                Arrival::Tick(later) => {
                    now = now.wrapping_add(later);
                    bar.ticked(now).0
                }
                Arrival::Rest => bar.rested(),
                Arrival::Paint(right) => bar.drawn(right).0,
            };
            prop_assert!(inside(bar), "{bar:?}");
            prop_assert!(bar.growth.is_none() && bar.light.is_none() || bar.moving, "{bar:?}");
        }
    }

    /// 塗りの割合は範囲の中。
    #[test]
    fn the_portion_is_within_the_span(low in -1000i32..1000, len in 1i32..1000, pos in -3000i32..3000) {
        let limits = Limits { low, high: low.saturating_add(len) };
        let bar = Bar { low: limits.low, high: limits.high, pos: limits.clamp(pos), shown: limits.clamp(pos), ..Bar::NEW };
        prop_assert_eq!(bar.limits(), limits);
        let portion = bar.portion();
        prop_assert!(portion.is_some_and(|portion| portion.span == len && (0..=len).contains(&portion.gone)), "{portion:?}");
    }

    /// 光は [`LIGHT_SPAN`] の幅。
    #[test]
    fn the_light_is_as_wide_as_its_span(light in any::<i32>()) {
        let (left, right) = light_ends(light);
        prop_assert_eq!(left, i64::from(light));
        prop_assert_eq!(right.saturating_sub(left), i64::from(LIGHT_SPAN));
    }

    /// 光は塗りの両端で薄く、真ん中で最も濃い。
    #[test]
    fn the_light_is_darkest_at_the_ends(right in 1i32..2000) {
        let whole = right.saturating_add(LIGHT_SPAN);
        let at = |gone: i32| share(Flow { light: gone.saturating_sub(LIGHT_SPAN), right });
        prop_assert_eq!(at(0), 0);
        prop_assert_eq!(at(whole), 0);
        prop_assert!(at(whole / 2) >= at(whole / 4));
    }

    /// 16 ビットの範囲は一語にして戻る。
    #[test]
    fn packed_ranges_unpack(word in any::<u32>()) {
        prop_assert_eq!(packed(unpacked(word)), Some(word));
    }
}
