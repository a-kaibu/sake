//! 折り返しの規則の試験。期待する値は Windows 実機 (guest/dwlines.golden) の出力から写した。

use proptest::prelude::*;

use super::{After, Class, breaks, class_of, mandatory};

/// dwlines の words・marks・kinsoku の並びの一部の折り返しは、測ったまとまりの印と同じ。地域の印の並びは guest/dwlbr.golden の flags。
#[test]
fn breaks_follow_the_measured_lines() {
    let wraps = |classes: &[Class]| breaks(classes).iter().map(|after| u8::from(*after != After::May)).collect::<Vec<_>>();
    assert_eq!(wraps(&[Class::Al, Class::Sp, Class::Al]), [0, 1, 1]);
    assert_eq!(wraps(&[Class::Op, Class::Al, Class::Cp, Class::Hy, Class::Al, Class::Sy, Class::Al, Class::Is, Class::Sp]), [0, 0, 0, 1, 0, 1, 0, 0, 1]);
    assert_eq!(wraps(&[Class::Op, Class::Id, Class::Id, Class::Cl, Class::Cl, Class::Ns, Class::Ns]), [0, 1, 0, 0, 0, 0, 1]);
    assert_eq!(breaks(&[Class::Al, Class::Cr, Class::Lf, Class::Al, Class::Bk]), [After::May, After::May, After::Must, After::May, After::Must]);
    assert_eq!(wraps(&[Class::Ri, Class::Ri, Class::Ri, Class::Ri, Class::Cm]), [0, 0, 0, 0, 1]);
    assert_eq!(breaks(&[]), []);
}

/// 表の範囲の端の文字と、表に無い文字の分類。
#[test]
fn classes_come_from_the_table() {
    let points = [0x0A, 0x20, 0x28, 0x3042, 0x3063, 0x61, 0x200B, 0x1_F1E6, 0xAC00, 0x1100, 0xFFFD, 0xFFFE, 0xFFFF, 0x1_0000, 0x10_FFFF];
    assert_eq!(points.map(class_of), [Class::Lf, Class::Sp, Class::Op, Class::Id, Class::Ns, Class::Al, Class::Zw, Class::Ri, Class::Id, Class::Jl, Class::Al, Class::Wj, Class::Wj, Class::Al, Class::Al]);
}

/// 分類の全て。
const CLASSES: [Class; 32] = [Class::Al, Class::B2, Class::Ba, Class::Bb, Class::Bk, Class::Cb, Class::Cl, Class::Cm, Class::Cp, Class::Cr, Class::Ex, Class::Gl, Class::Hy, Class::Id, Class::In, Class::Is, Class::Jl, Class::Jt, Class::Jv, Class::Lf, Class::Nl, Class::Ns, Class::Nu, Class::Op, Class::Po, Class::Pr, Class::Qu, Class::Ri, Class::Sp, Class::Sy, Class::Wj, Class::Zw];

fn classes() -> impl Strategy<Value = Vec<Class>> {
    prop::collection::vec(prop::sample::select(CLASSES.to_vec()), 0..12)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 改行の後ろ (CR と LF の間を除く) は必ず折り返し、改行・空白・ZW の前では折り返さない。
    #[test]
    fn breaks_keep_the_line_end_rules(classes in classes()) {
        let after = breaks(&classes);
        prop_assert_eq!(after.len(), classes.len());
        for (index, (class, after)) in classes.iter().zip(&after).enumerate() {
            let next = classes.get(index.saturating_add(1));
            let joined_pair = *class == Class::Cr && next == Some(&Class::Lf);
            prop_assert_eq!(*after == After::Must, mandatory(*class) && !joined_pair, "{:?} {}", classes, index);
            if *after == After::Can && !mandatory(*class) {
                prop_assert!(!matches!(next, Some(Class::Sp | Class::Zw | Class::Bk | Class::Cr | Class::Lf | Class::Nl)), "{:?} {}", classes, index);
            }
        }
        if let Some(last) = after.last() {
            prop_assert_ne!(*last, After::May);
        }
    }

    #[test]
    fn a_point_beyond_unicode_is_an_ordinary_letter(point in 0x11_0000_u32..) {
        prop_assert!(matches!(class_of(point), Class::Al));
    }
}
