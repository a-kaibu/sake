//! 種類の分け方の、全ての種類についての性質。Windows 実機との照合は guest/varhold.c の縦断試験。

use super::{ARRAY, BYREF, Held, Refusal, Sides, Target, Together, class_id, held, target, together};

/// 全ての種類で、VARIANT の種類は旗の無い 24 個と、配列・参照・両方の旗の付いた 22 個ずつだけ。参照は放すものを持たず、VT_CLSID はどれも種類でない。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_variant_clearing() {
    let kind: u16 = kani::any();
    let base = kind & 0xFFF;
    let flags = kind & 0xF000;
    let known = base <= 0xE || (0x10..=0x17).contains(&base) || base == 0x24;
    let whole = known && (flags == 0 || (matches!(flags, 0x2000 | 0x4000 | 0x6000) && base > 1));
    assert_eq!(held(kind).is_some(), whole);
    match held(kind) {
        Some(Held::Array) => assert_eq!(flags, ARRAY),
        Some(Held::Text) => assert_eq!(kind, 8),
        Some(Held::Object) => assert!(kind == 9 || kind == 0xD),
        Some(Held::Record) => assert_eq!(kind, 0x24),
        Some(Held::Plain) => assert!(flags & BYREF != 0 || (flags == 0 && !matches!(base, 8 | 9 | 0xD | 0x24))),
        None => {}
    }
    if class_id(kind) {
        assert!(held(kind).is_none());
    }
}

/// 全ての参照で、値の大きさは 8 バイトまでで、参照の先が在るのは配列か、旗の無い VARIANT の種類 (VT_EMPTY と VT_NULL を除く) だけ。
#[kani::proof]
#[kani::unwind(1)]
fn variant_targets() {
    let kind: u16 = kani::any();
    match target(kind) {
        Some(Target::Array) => assert!(kind & ARRAY != 0),
        found => {
            assert!(kind & ARRAY == 0);
            assert_eq!(found.is_some(), held(kind | BYREF).is_some());
            if let Some(Target::Bytes(bytes)) = found {
                assert!(matches!(bytes, 1 | 2 | 4 | 8));
                assert_eq!(held(kind & !BYREF), Some(Held::Plain));
            }
        }
    }
}

/// 全ての種類の組で、値として比べるのは参照でも配列でもない VARIANT の種類どうしだけで、VT_INT の他は左右を入れ替えても比べ方が同じ。配列が右に在れば必ず型の違い。
#[kani::proof]
#[kani::unwind(3)]
fn oleaut_compare_kinds() {
    let (left, right): (u16, u16) = (kani::any(), kani::any());
    let found = together(Sides { left: left, right: right });
    if found == Together::Values {
        for kind in [left, right] {
            assert!(held(kind).is_some() && kind & (ARRAY | BYREF) == 0 && !matches!(kind, 9 | 0xA));
        }
        if left != 0x16 {
            assert_eq!(together(Sides { left: right, right: left }), Together::Values);
        }
    }
    assert_eq!(found == Together::Codes, left == 0xA && right == 0xA);
    if right & ARRAY != 0 {
        assert_eq!(found, Together::Refused(Refusal::Mismatch));
    }
    if right == 0x16 {
        assert_eq!(found, Together::Refused(Refusal::BadKind));
    }
}
