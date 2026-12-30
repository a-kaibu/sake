//! ダイアログの単位の性質の試験。

use proptest::prelude::*;

use super::{Base, Units, centered, command_id, font_height, sunken_border, to_pixels};
use crate::template::Styles;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 基準の単位が 4 と 8 なら、単位はそのまま画素になる。
    #[test]
    fn the_smallest_base_keeps_the_units(x in any::<i16>(), y in any::<i16>(), cx in any::<i16>(), cy in any::<i16>()) {
        let units = Units { x: x.into(), y: y.into(), cx: cx.into(), cy: cy.into() };
        prop_assert_eq!(to_pixels(units, Base { across: 4, down: 8 }), [units.x, units.y, units.cx, units.cy]);
    }

    /// 真ん中に置いた箱は範囲の中にある。
    #[test]
    fn a_centered_box_is_inside_the_range(low in -1000i32..1000, width in 0i32..1000, size in 0i32..1000) {
        prop_assume!(size <= width);
        let high = low.saturating_add(width);
        let left = centered(low..high, size).unwrap();
        prop_assert!(left >= low && left.saturating_add(size) <= high);
    }

    /// WM_COMMAND の番号は下の語だけ。
    #[test]
    fn a_command_carries_the_low_word(id: u32) {
        prop_assert_eq!(u64::from(command_id(id)), u64::from(id) % 0x1_0000);
    }

    /// 書体が大きいほど、高さ (負の値) は小さくなる。
    #[test]
    fn a_larger_font_is_taller(points in 0u16..1000) {
        prop_assert!(font_height(points.saturating_add(1)) <= font_height(points));
    }
}

proptest! {
    #[test]
    fn child_edges_add_up(style in any::<u32>(), ex_style in any::<u32>()) {
        let want = i32::from(style & 0x0080_0000 != 0).saturating_add(i32::from(ex_style & 0x0002_0000 != 0)).saturating_add(if ex_style & 0x200 == 0 { 0 } else { 2 });
        prop_assert_eq!(super::child_edge(crate::template::Styles { style, ex_style }), want);
    }
}

proptest! {
    #[test]
    fn a_border_becomes_a_sunken_edge(style in any::<u32>(), ex_style in any::<u32>()) {
        let made = sunken_border(Styles { style, ex_style });
        if style & 0x0080_0000 == 0 {
            prop_assert_eq!((made.style, made.ex_style), (style, ex_style));
        } else {
            prop_assert_eq!((made.style, made.ex_style), (style ^ 0x0080_0000, ex_style | 0x200));
        }
    }
}

proptest! {
    #[test]
    fn the_default_id_is_tagged(id in proptest::option::of(proptest::prelude::any::<u32>())) {
        let answer = super::default_id_answer(id);
        let expected = match id {
            Some(0) => (0, 0),
            Some(id) => (0x534B, id & 0xFFFF),
            None => (0x534B, 1),
        };
        prop_assert_eq!((answer >> 16, answer & 0xFFFF), expected);
    }
}
