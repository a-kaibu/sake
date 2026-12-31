//! 書式の読み方の試験。

use proptest::prelude::*;

use super::{Argument, arguments, ascii, render};

proptest! {
    /// 書式の引数は、幅や精度や間の文字によらず、書いた順に一つずつになる。`%%` は引数を読まない。32 ビットで増えた字を
    /// 使う書式は断る。
    #[test]
    fn a_format_reads_its_arguments_in_order(pieces in prop::collection::vec((0usize..8, "[-#]?0?[0-9]{0,2}(\\.[0-9])?", "[a-z ]{0,3}"), 0..6), later in prop::sample::select(vec!["%w", "%tc", "%I64d", "%p", "%S", "%C", "%lc", "%ls"])) {
        let kinds = [("d", Argument::Signed), ("i", Argument::Signed), ("u", Argument::Unsigned), ("x", Argument::Unsigned), ("c", Argument::Unsigned), ("ld", Argument::Long), ("lX", Argument::Long), ("s", Argument::Text)];
        let mut format = String::from("%%");
        let mut expected = Vec::new();
        for (at, width, after) in &pieces {
            let (kind, argument) = kinds[*at];
            format.push_str(&format!("%{width}{kind}{after}"));
            expected.push(argument);
        }
        prop_assert_eq!(arguments(format.as_bytes()), Some(expected));
        prop_assert_eq!(arguments(format!("{format}{later}").as_bytes()), None);
    }

    /// ASCII の値は、ASCII の文字だけが持つ。
    #[test]
    fn only_ascii_units_have_an_ascii_value(unit in prop_oneof![0u16..0x200, any::<u16>()]) {
        prop_assert_eq!(ascii(unit), u8::try_from(unit).ok().filter(u8::is_ascii));
    }
}

proptest! {
    #[test]
    fn shortfalls_add_up_to_the_width(width in 0i32..100, precision in -1i32..100, digits in 1i32..20, negative: bool) {
        let got = super::shortfall(super::Digits { width, precision, digits }, negative);
        prop_assert_eq!(got.zeros, precision.saturating_sub(digits));
        let used = digits.saturating_add(got.zeros.max(0)).saturating_add(i32::from(negative));
        prop_assert_eq!(got.fill, width.saturating_sub(used));
        let spec = super::Spec { left: false, prefix: false, zero: false, width, precision, size: super::Size::Plain };
        prop_assert_eq!(super::short_of(spec, digits), width.saturating_sub(digits));
    }
}

proptest! {
    #[test]
    fn digits_are_the_formatted_ones_reversed(magnitude in any::<u64>()) {
        let reversed = |text: String| text.bytes().rev().map(u16::from).collect::<Vec<u16>>();
        prop_assert_eq!(render::reversed_digits(magnitude, 10, false).to_vec(), reversed(magnitude.to_string()));
        prop_assert_eq!(render::reversed_digits(magnitude, 16, false).to_vec(), reversed(format!("{magnitude:x}")));
        prop_assert_eq!(render::reversed_digits(magnitude, 16, true).to_vec(), reversed(format!("{magnitude:X}")));
    }
}
