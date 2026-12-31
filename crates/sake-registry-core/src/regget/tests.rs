//! RegGetValue の大きさ・書くもの・絞りの性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::{DATATYPE_MISMATCH, Delivery, Expanded, Filter, Lengths, Shape, Sizes, ValueKind, Stored, UNSUPPORTED_TYPE, Unit, allows, delivery, filtered, too_wide};

/// RRF_RT_ANY
const ANY: u32 = 0xFFFF;

fn shape() -> impl Strategy<Value = Shape> {
    prop_oneof![Just(Shape::Raw), Just(Shape::Text), Just(Shape::Multi)]
}

fn unit() -> impl Strategy<Value = Unit> {
    prop_oneof![Just(Unit::Byte), Just(Unit::Word)]
}

/// 文字 `chars` 個の中身の後に 0 の単位が `zeros` 個ある値。終わりに 0 が無ければ読むときに一つ足してある。
fn value(shape: Shape, unit: Unit, chars: u32, zeros: u32, expanded: Option<usize>) -> Stored {
    let step = unit.bytes();
    let raw = chars.saturating_add(zeros).saturating_mul(step);
    let once = if zeros == 0 && shape != Shape::Raw { raw.saturating_add(step) } else { raw };
    let mut bytes = vec![0x41; usize::try_from(chars.saturating_mul(step)).unwrap()];
    bytes.resize(usize::try_from(once).unwrap(), 0);
    Stored {
        bytes,
        under: None,
        sizes: Sizes::of(shape, unit, Lengths { raw, once }, zeros >= 2),
        expanded: expanded.map(|length| Expanded::new(unit, vec![0x42; length]).unwrap()),
    }
}

fn stored() -> impl Strategy<Value = (Unit, Stored)> {
    (shape(), unit(), 0u32..40, 0u32..3, prop::option::of(1usize..60))
        .prop_map(|(shape, unit, chars, zeros, expanded)| (unit, value(shape, unit, chars, zeros, expanded.filter(|_| shape == Shape::Text))))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 読むのに要る大きさは、足し切った大きさを超えない。
    #[test]
    fn the_threshold_never_passes_the_full_size((_, value) in stored()) {
        prop_assert!(value.sizes.threshold <= value.sizes.full);
    }

    /// 入れ物が無ければ何も書かずに成功する。
    #[test]
    fn no_buffer_writes_nothing((unit, value) in stored()) {
        let Delivery { answer, fill, .. } = delivery(unit, value, None);
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(fill, None);
    }

    /// 失敗は ERROR_WinError::MORE_DATA だけで、同じ値を答えた大きさの入れ物に読めば成功する。
    #[test]
    fn the_answered_size_is_enough((unit, value) in stored(), room in 0u32..200) {
        let first = delivery(unit, value.clone(), Some(room));
        if let Err(error) = first.answer {
            prop_assert_eq!(error, WinError::MORE_DATA);
            // ANSI の版の展開は、答える大きさに 1 文字多い入れ物が要る。
            prop_assert_eq!(delivery(unit, value, Some(first.size.saturating_add(1))).answer, Ok(()));
        }
    }

    /// 成功で書くバイトは、答える大きさを超えない。
    #[test]
    fn what_is_written_is_within_the_answer((unit, value) in stored(), room in 0u32..200) {
        let Delivery { size, answer, fill } = delivery(unit, value, Some(room));
        if let (Ok(()), Some(fill)) = (answer, fill) {
            prop_assert!(fill.over.unwrap_or(fill.stored).len() <= usize::try_from(size).unwrap());
        }
    }

    /// 全部の種類を許す絞りは、渡した答えをそのまま返す。
    #[test]
    fn any_type_keeps_the_delivered_answer(kind in any::<u32>(), length in any::<u32>(), failed in any::<bool>()) {
        let delivered = if failed { Err(WinError::MORE_DATA) } else { Ok(()) };
        prop_assert_eq!(filtered(Filter(ANY), ValueKind(kind), length, delivered), delivered);
    }

    /// 絞りで断る答えは、許さない種類か幅を超える REG_BINARY だけ。
    #[test]
    fn refusals_come_from_the_type_or_the_width(flags in any::<u32>(), kind in 0u32..13, length in 0u32..20) {
        let answer = filtered(Filter(flags), ValueKind(kind), length, Ok(()));
        if !allows(Filter(flags), ValueKind(kind)) {
            prop_assert_eq!(answer, Err(UNSUPPORTED_TYPE));
        } else if too_wide(Filter(flags), ValueKind(kind), length) {
            prop_assert_eq!(answer, Err(DATATYPE_MISMATCH));
        } else {
            prop_assert_eq!(answer, Ok(()));
        }
    }
}

proptest! {
    #[test]
    fn a_terminated_text_is_closed_after_two_terminators(unit in unit(), text in prop::collection::vec(1u8..=255, 0..20), count in 0u32..1000) {
        let once = unit.terminated(&text);
        prop_assert_eq!(once.len(), text.len().saturating_add(usize::try_from(unit.length(1)).unwrap()));
        prop_assert!(!unit.closed(&once));
        prop_assert!(unit.closed(&unit.terminated(&once)));
        prop_assert_eq!(unit.length(count), count.saturating_mul(unit.bytes()));
    }
}
