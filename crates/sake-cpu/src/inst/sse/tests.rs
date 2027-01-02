//! このモジュールの試験。

use super::Predicate;

/// 述語の番号と意味は、マニュアルの表 (CMPPD の imm8) を Rust の f64 の比較で書いたものと、全ての順序で同じ。
#[test]
fn predicates_hold_for_the_orders_of_the_manual() {
    let manual: [(fn(f64, f64) -> bool, bool); 8] = [
        (|a, b| a == b, false),
        (|a, b| a < b, true),
        (|a, b| a <= b, true),
        (|a, b| a.is_nan() || b.is_nan(), false),
        (|a, b| a != b, false),
        (|a, b| a.is_nan() || b.is_nan() || a >= b, true),
        (|a, b| a.is_nan() || b.is_nan() || a > b, true),
        (|a, b| !(a.is_nan() || b.is_nan()), false),
    ];
    for ((imm, predicate), (holds, signaling)) in (0u8..).zip(Predicate::ALL).zip(manual) {
        assert_eq!(Predicate::from_imm(imm), predicate);
        assert_eq!(Predicate::from_imm(imm | 0xF8), predicate, "上位のビットは見ない");
        assert_eq!(predicate.number(), u32::from(imm));
        assert_eq!(predicate.quiet().raises(), signaling, "{predicate:?}");
        for (a, b) in [(1.0, 2.0), (2.0, 1.0), (1.0, 1.0), (0.0, -0.0), (f64::NAN, 1.0), (1.0, f64::NAN), (f64::NAN, f64::NAN), (f64::INFINITY, f64::NEG_INFINITY)] {
            assert_eq!(predicate.holds(a.partial_cmp(&b)), holds(a, b), "{predicate:?} {a} {b}");
        }
    }
}
