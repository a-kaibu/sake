//! 文字のレイアウトの、値を全て調べる証明。

use sake_dwrite_core::ink::is_bare;
use sake_dwrite_core::levels::{Side, is_backward, side_of};
use sake_dwrite_core::proofs::any_cluster;
use sake_dwrite_core::units::is_selector;
use sake_dwrite_core::wrap::Role;

use sake_dwrite_core::layout::measured::conditioned;

/// MUST_BREAK は必ず折り返し、MAY_NOT_BREAK は折り返さず、他の条件は文字の折り返しのまま。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_break_conditions() {
    let (wraps, condition): (bool, u32) = (kani::any(), kani::any());
    let (after, forced) = conditioned(wraps, condition);
    assert_eq!(forced, condition == 3);
    assert_eq!(after, forced || wraps && condition != 2);
}

/// 左から書く字は、右から書く文字でも、数字でも、字を描かない文字でもない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_levels_sides() {
    let (point, (_, cluster)): (u32, _) = (kani::any(), any_cluster());
    match side_of(point, cluster.role) {
        Some(Side::Letter) => assert!(!is_backward(point) && !is_bare(point) && !is_selector(point) && point >= 0x41),
        Some(Side::Digit) => assert!(point >= 0x30 && point <= 0x39),
        Some(Side::Blank) => assert!(cluster.role == Role::Space),
        Some(Side::Cut) => assert!(is_bare(point)),
        None => {}
    }
}

/// 字を描かない文字と異体字の選択は重ならず、どちらも空白 U+0020 を含まない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_typeset_characters() {
    let point: u32 = kani::any();
    assert!(!(is_bare(point) && is_selector(point)));
    if is_selector(point) {
        assert!(point >= 0xFE00 && point <= 0xE_01EF);
    }
    if is_bare(point) {
        assert!(point != 0x20 && point <= 0x2029);
    }
}
