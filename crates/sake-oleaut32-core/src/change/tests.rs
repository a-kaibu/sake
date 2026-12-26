use proptest::prelude::*;
use sake_variant::Refused;
use sake_variant::locale::Locale;

use super::{Amount, Asked, BYTES, Content, DATE, DECIMAL, DISPATCH, EMPTY, ERROR, Kind, NULL, Number, Plan, Scalar, TEXT, TRUTH, UNKNOWN, Whole, from_text, interface, number, number_words, plan, scalar, spelled, words};

/// 整数の種類と、その番号と値の範囲。
const WHOLES: [(u16, i128, i128); 8] = [
    (0x10, -(1 << 7), (1 << 7) - 1),
    (0x11, 0, (1 << 8) - 1),
    (2, -(1 << 15), (1 << 15) - 1),
    (0x12, 0, (1 << 16) - 1),
    (3, -(1 << 31), (1 << 31) - 1),
    (0x13, 0, (1 << 32) - 1),
    (0x14, -(1 << 63), (1 << 63) - 1),
    (0x15, 0, (1 << 64) - 1),
];

/// 範囲の端の近くが混ざる、64 ビットの値。
fn bits() -> impl Strategy<Value = u64> {
    prop_oneof![
        any::<u64>(),
        (0..65_u32, -2..3_i64).prop_map(|(shift, near)| 1_u64.checked_shl(shift).unwrap_or(0).wrapping_add_signed(near)),
    ]
}

/// 規則に名前の出る種類が主で、他の値も混ざる。
fn kinds() -> impl Strategy<Value = u16> {
    let named = proptest::sample::select(&[EMPTY, NULL, 2, 3, DATE, TEXT, DISPATCH, ERROR, TRUTH, UNKNOWN, DECIMAL, BYTES][..]);
    prop_oneof![8 => named, 1 => 0..0x20_u16, 1 => any::<u16>()]
}

fn contents() -> impl Strategy<Value = Content<u32>> {
    prop_oneof![
        Just(Content::Nothing),
        bits().prop_map(|bits| Content::Bits(Kind::Double, bits)),
        any::<u32>().prop_map(Content::Error),
        any::<[u32; 4]>().prop_map(Content::Decimal),
        proptest::option::of(1..100_u32).prop_map(Content::Text),
        proptest::option::of(1..100_u32).prop_map(Content::Object),
        any::<u32>().prop_map(Content::Array),
        Just(Content::Other),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn words_carry_the_kind_and_the_bits(kind in any::<u16>(), bits in any::<u64>()) {
        let [first, second, low, high] = words(kind, bits);
        prop_assert_eq!((first, second), (u32::from(kind), 0));
        prop_assert_eq!(u64::from(low) | u64::from(high) << 32, bits);
    }

    #[test]
    fn whole_numbers_of_another_width_overflow_outside_their_range(from in 0..8_usize, to in 0..8_usize, bits in bits()) {
        let (from_kind, ..) = WHOLES[from];
        let (to_kind, lowest, highest) = WHOLES[to];
        let source = Kind::of(from_kind).expect("整数の種類");
        let Kind::Whole(whole) = source else { panic!("整数の種類") };
        let value = whole.value(bits);
        let made = number(Content::<u32>::Bits(source, bits), to_kind);
        let width = |index: usize| match index { 0 | 1 => 8, 2 | 3 => 16, 4 | 5 => 32, _ => 64 };
        // 同じ幅の整数どうしは、範囲を見ずにビットを写す (VarI4FromUI4 と同じ)。
        if width(from) != width(to) && (value < lowest || value > highest) {
            prop_assert_eq!(made, Err(Refused::Overflow));
        } else {
            let Ok(Number::Words([kind, _, low, high])) = made else { panic!("範囲の中の値は四語になる") };
            prop_assert_eq!(kind, u32::from(to_kind));
            let mask = u64::MAX.checked_shr(64_u32.saturating_sub(width(to))).expect("幅は 64 まで");
            prop_assert_eq!((u64::from(low) | u64::from(high) << 32) & mask, u64::try_from(value & i128::from(mask)).expect("下の 64 ビット"));
        }
    }

    #[test]
    fn a_spelled_whole_number_reads_back(index in 0..8_usize, bits in bits()) {
        let (kind, ..) = WHOLES[index];
        let asked = Asked { kind: TEXT, flags: 0, locale: 0x409 };
        let source = Kind::of(kind).expect("整数の種類");
        let Ok(Number::Spell(amount)) = number(Content::<u32>::Bits(source, bits), TEXT) else { panic!("数は文字列になる") };
        let text = spelled(&amount, kind, asked, Locale::English).expect("整数は書ける");
        let Amount::Whole(_, value) = amount else { panic!("整数の量") };
        prop_assert_eq!(&text, &value.to_string());
        let units: Vec<u16> = text.encode_utf16().collect();
        let read = from_text(&units, kind, Locale::English, || 2026).expect("書いた整数は読める");
        let Ok(Number::Words(direct)) = number(Content::<u32>::Bits(source, bits), kind) else { panic!("同じ種類へは四語") };
        prop_assert_eq!(read, direct);
    }

    #[test]
    fn objects_only_move_between_the_object_kinds(content in contents(), source in kinds(), target in kinds()) {
        let asked = Asked { kind: target, flags: 0, locale: 0 };
        let object_target = matches!(target, DISPATCH | UNKNOWN);
        match plan(content.clone(), source, asked) {
            Ok(Plan::KeepObject(object)) => prop_assert!(object_target && content == Content::Object(object)),
            Ok(Plan::AskObject(object)) => prop_assert!(object_target && source != target && content == Content::Object(Some(object))),
            Ok(Plan::Write([kind, ..])) => {
                prop_assert!(matches!(target, EMPTY | NULL | ERROR | DECIMAL) || source == target);
                if !matches!(content, Content::Decimal(_)) {
                    prop_assert_eq!(kind, u32::from(target));
                }
            }
            Ok(Plan::Scalar(Scalar::Number(made))) => prop_assert!(!object_target && made == content),
            Ok(Plan::Scalar(Scalar::Text(string))) => prop_assert!(!object_target && content == Content::Text(string) && (string.is_some() || target == TEXT)),
            Ok(Plan::BytesOfText(_) | Plan::CopyBytes(_) | Plan::TextOfBytes(_) | Plan::Scalar(Scalar::DefaultProperty)) => {}
            Err(refused) => prop_assert!(refused == Refused::Mismatch || (refused == Refused::Invalid && target == TRUTH)),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// VT_EMPTY は文字列と数になり、VT_NULL は VT_NULL にしかならない。
    #[test]
    fn a_value_without_content_follows_the_table(from_null in any::<bool>(), target in kinds()) {
        let source = if from_null { NULL } else { EMPTY };
        let asked = Asked { kind: target, flags: 0, locale: 0 };
        let made = plan(Content::<u32>::Nothing, source, asked);
        let expected = if target == NULL || (target == EMPTY && !from_null) {
            Ok(Plan::Write(words(target, 0)))
        } else if from_null || matches!(target, DISPATCH | UNKNOWN | ERROR | BYTES) {
            Err(Refused::Mismatch)
        } else {
            Ok(Plan::Scalar(Scalar::Number(Content::Nothing)))
        };
        prop_assert_eq!(made, expected);
    }

    /// 中身の無い値は、空の文字列か 0 の数になる。
    #[test]
    fn a_value_without_content_is_empty_text_or_zero(index in 0..8_usize) {
        let (kind, ..) = WHOLES[index];
        prop_assert_eq!(number(Content::<u32>::Nothing, TEXT), Ok(Number::EmptyText));
        prop_assert_eq!(number(Content::<u32>::Nothing, kind), Ok(Number::Words(words(kind, 0))));
    }

    /// NULL の文字列は、文字列には空として写し、真偽の値は引数の誤り、他の数は型の不一致。
    #[test]
    fn a_null_string_follows_the_table(target in kinds()) {
        let asked = Asked { kind: target, flags: 0, locale: 0 };
        let made = scalar(Content::<u32>::Text(None), TEXT, asked);
        let expected = match target {
            TEXT => Ok(Scalar::Text(None)),
            TRUTH => Err(Refused::Invalid),
            _ => Err(Refused::Mismatch),
        };
        prop_assert_eq!(made, expected);
    }

    /// 真偽の値は、旗が無ければ中身の数で、綴る旗があれば True か False。
    #[test]
    fn a_truth_value_is_spelled_by_its_flags(value in prop_oneof![Just(0_i16), Just(-1), any::<i16>()], spelling in any::<bool>()) {
        let asked = Asked { kind: TEXT, flags: if spelling { 2 } else { 0 }, locale: 0x409 };
        let text = spelled(&Amount::Truth(value), TRUTH, asked, Locale::English).expect("真偽の値は書ける");
        let expected = match (spelling, value) {
            (true, 0) => "False".to_owned(),
            (true, _) => "True".to_owned(),
            (false, _) => value.to_string(),
        };
        prop_assert_eq!(text, expected);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 4 バイトの整数を VT_I8 にすると、符号を延ばした 64 ビットになる。
    #[test]
    fn a_long_widens_with_its_sign(value in prop_oneof![Just(i32::MIN), Just(-1), Just(i32::MAX), any::<i32>()]) {
        let made = number_words(&Amount::Whole(Whole::Long, i128::from(value)), 0x14).expect("VT_I8 に入る");
        prop_assert_eq!(made, words(0x14, i64::from(value).cast_unsigned()));
    }

    /// 頼む口は、VT_DISPATCH が IDispatch ({00020400-0000-0000-C000-000000000046})、他は IUnknown。
    #[test]
    fn only_dispatch_asks_for_the_dispatch_interface(kind in kinds()) {
        let first: u32 = if kind == DISPATCH { 0x0002_0400 } else { 0 };
        let mut expected = [0; 16];
        expected[..4].copy_from_slice(&first.to_le_bytes());
        expected[8] = 0xC0;
        expected[15] = 0x46;
        prop_assert_eq!(interface(kind), expected);
    }
}
