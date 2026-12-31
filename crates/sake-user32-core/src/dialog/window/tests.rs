//! ダイアログの様式と子の長方形の性質の試験。

use proptest::prelude::*;
use sake_geom::Point;

use super::{TemplateStyle, child_box, child_style, child_template, created, frame_bits, kept_frame, measured};
use crate::template::Styles;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 測っていない下の語の印か、拡張の様式か、単独の DS_CONTEXTHELP があれば受けない。
    #[test]
    fn only_measured_styles_are_accepted(style: u32, ex_style in prop_oneof![Just(0_u32), Just(0x0080_u32), any::<u32>()]) {
        let known = 0x0001 | 0x0004 | 0x0008 | 0x0040 | 0x0080 | 0x0200 | 0x0800 | 0x2000;
        let lone_help = style & 0x2000 != 0 && style & 0x0080 == 0;
        prop_assert_eq!(measured(Styles { style, ex_style }), style & 0xFFFF & !known == 0 && !lone_help && ex_style & !0x0080 == 0);
    }

    /// 枠の語は下の語と WS_VISIBLE を持たず、二つのポップアップだけが枠を作り替えない。
    #[test]
    fn the_frame_bits_are_the_upper_word(style in prop_oneof![any::<u32>(), Just(0x80C8_0000), Just(0x9040_00C0)]) {
        let bits = frame_bits(style);
        prop_assert_eq!(bits & 0x1000_FFFF, 0);
        prop_assert_eq!(bits & 0x0400_0000, 0x0400_0000);
        let upper = style & 0xEBFF_0000;
        prop_assert_eq!(kept_frame(bits).is_some(), upper == 0x80C8_0000 || upper == 0x8040_0000);
    }

    /// 枠の様式とテンプレートの下の語は、どれも作る様式に残る。
    #[test]
    fn a_dialog_keeps_the_template_bits(style: u32, ex_style: u32, template: u32, asked: u32) {
        let made = created(Styles { style, ex_style }, TemplateStyle(Styles { style: template, ex_style: asked }));
        prop_assert_eq!(made.style, style | (template & 0xFFFF) | 4);
        prop_assert_eq!(made.ex_style & ex_style, ex_style);
        prop_assert_eq!(made.ex_style & !ex_style & !0x0001_0481, 0);
        prop_assert_eq!(made.ex_style & 0x80, (ex_style | asked) & 0x80);
        prop_assert_eq!(made.ex_style & 0x0001_0000, 0x0001_0000);
    }

    /// 子の長方形は、親の左上を動かした分だけ動き、大きさは変わらない。
    #[test]
    fn a_child_box_moves_with_the_client(x in -1000_i32..1000, y in -1000_i32..1000, width in 0_i32..1000, height in 0_i32..1000, left in -1000_i32..1000, top in -1000_i32..1000) {
        let made = child_box(Point { x: left, y: top }, [x, y, width, height]);
        let at_origin = child_box(Point { x: 0, y: 0 }, [x, y, width, height]);
        prop_assert_eq!(made.left, at_origin.left.saturating_add(left));
        prop_assert_eq!(made.top, at_origin.top.saturating_add(top));
        prop_assert_eq!([made.right.saturating_sub(made.left), made.bottom.saturating_sub(made.top)], [width, height]);
    }

    /// 子のテンプレートは、足してもよい三つの印の他が測った様式のときだけで、作る様式は WS_VISIBLE を外して DS_3DLOOK を持つ。
    #[test]
    fn a_child_template_is_the_measured_one(style in prop_oneof![any::<u32>(), Just(0x4000_0440_u32), Just(0x5001_0444_u32)]) {
        let style_bits = TemplateStyle(Styles { style, ex_style: 0 });
        prop_assert_eq!(child_template(style_bits), style & !0x1001_0004 == 0x4000_0440);
        let made = child_style(style_bits);
        prop_assert_eq!(made & 0x1000_0004, 4);
        prop_assert_eq!(made & !0x1000_0004, style & !0x1000_0004);
    }
}
