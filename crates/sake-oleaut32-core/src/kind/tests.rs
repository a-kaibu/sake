//! 種類の分け方の、全ての種類についての性質。

use proptest::prelude::*;

use super::{ARRAY, BYREF, Refusal, Sides, Together, class_id, hard, held, referred, seen, target, together};

proptest! {
    /// 参照の旗と VT_HARDTYPE は、他のビットを変えずに外れる。
    #[test]
    fn flags_come_off_alone(kind: u16) {
        prop_assert_eq!(referred(kind) | (kind & BYREF), kind);
        prop_assert_eq!(referred(kind) & BYREF, 0);
        prop_assert_eq!(seen(kind) | if hard(kind) { 0x8000 } else { 0 }, kind);
        prop_assert!(!hard(seen(kind)));
    }

    /// VT_CLSID は持ち方が無く、配列の旗の在る参照の先は配列。
    #[test]
    fn kinds_without_a_holding_have_no_value(kind: u16) {
        let holding = held(kind);
        prop_assert!(!class_id(kind) || holding.is_none());
        let element = target(kind);
        prop_assert!(kind & ARRAY == 0 || element == Some(super::Target::Array));
    }

    /// 断る組の HRESULT は、型の食い違いか知らない種類。
    #[test]
    fn refusals_name_one_of_two_errors(left: u16, right: u16) {
        if let Together::Refused(refusal) = together(Sides { left, right }) {
            let code = refusal.hresult();
            prop_assert_eq!(code == super::DISP_E_TYPEMISMATCH, refusal == Refusal::Mismatch);
            prop_assert_eq!(code == super::DISP_E_BADVARTYPE, refusal == Refusal::BadKind);
        }
    }
}
