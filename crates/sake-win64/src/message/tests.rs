//! [`super`] の試験。

use super::*;

proptest::proptest! {
    /// 断らなければ、32 ビットへ渡す語の下の 32 ビットは渡された値の下の 32 ビットで、長さは変わらない。
    #[test]
    fn narrowing_keeps_the_low_words(message in proptest::sample::select(vec![0x031A_u64, 0x0400]), wparam: u64, lparam: u64) {
        let mut values = [1, message, wparam, lparam];
        if narrow_words("DefSubclassProc", &mut values).is_ok() {
            proptest::prop_assert_eq!(values[2] & 0xFFFF_FFFF, wparam & 0xFFFF_FFFF);
            proptest::prop_assert_eq!(values[3] & 0xFFFF_FFFF, lparam & 0xFFFF_FFFF);
        }
    }
}

/// WM_THEMECHANGED の user32 の形だけを 32 ビットの語にし、戻すと化ける値は断る。
#[test]
fn the_theme_words_keep_their_widening() {
    let call = |message: u64, wparam: u64, lparam: u64| {
        let mut values = [1, message, wparam, lparam];
        narrow_words("DefSubclassProc", &mut values).map(|()| (values[2], values[3]))
    };
    assert_eq!(call(0x031A, u64::MAX, 0x8000_0001), Ok((0xFFFF_FFFF, 0xFFFF_FFFF_8000_0001)));
    assert_eq!(call(0x031A, 7, 9), Ok((7, 9)));
    assert_eq!(call(0x0400, u64::MAX, 0x8000_0001), Ok((u64::MAX, 0x8000_0001)));
    assert!(call(0x031A, 0xFFFF_FFFF, 0).is_err());
    assert!(call(0x031A, 0, 0xFFFF_FFFF_8000_0001).is_err());
}

/// WM_NCCREATE の CREATESTRUCT は写しを渡し、値の LPARAM はそのまま、知らないメッセージは断る。
#[test]
fn a_structure_is_copied_for_the_narrow_function() {
    let call = |message: u32, lparam: u64| {
        let mut args = [Arg::Word(1), Arg::Word(message), Arg::Word(0), Arg::Word(0x1000)];
        lower("DefSubclassProc", &[1, u64::from(message), 0, lparam], &mut args).map(|()| args[3])
    };
    assert_eq!(call(WM_NCCREATE, 0x1000), Ok(Arg::Copy(Copy { at: 0x1000, kind: Kind::Struct("CREATESTRUCTA"), count: 1, direction: Direction::Read })));
    assert_eq!(call(0x000C, 0x1000), Ok(Arg::Word(0x1000)));
    assert_eq!(call(0x004E, 0x1000), Err(Unshaped { message: 0x004E }));
    assert_eq!(call(0x004E, 0), Ok(Arg::Word(0x1000)));
}

proptest::proptest! {
    /// 答えによらず書き戻すのは UAHMEASUREMENUITEM の写しだけ。
    #[test]
    fn only_the_measured_item_is_always_written(at in proptest::num::u32::ANY, message in proptest::sample::select(vec![0x0091_u32, 0x0092, 0x0093, 0x0094])) {
        let Lparam::Pointed(kind) = lparam(Sent { message, wparam: 0 }) else { panic!("{message:#x}") };
        let copy = Copy { at, kind, count: 1, direction: Direction::Read };
        proptest::prop_assert_eq!(always_written(copy), message == 0x0094);
    }

    /// 長方形はそのまま、番地の欄は後ろの WINDOWPOS を指し、置くのは境の下。
    #[test]
    fn the_calc_size_block_is_widened(narrow in proptest::collection::vec(proptest::num::u8::ANY, 80), top in 0x1000..0x1_0000_0000_u64) {
        let laid = lay(Content::CalcSize(&narrow), top).unwrap();
        proptest::prop_assert_eq!(laid.bytes.len(), 96);
        proptest::prop_assert_eq!(laid.at % 16, 0);
        proptest::prop_assert!(laid.at.saturating_add(96) <= top && top < laid.at.saturating_add(112));
        proptest::prop_assert_eq!(&laid.bytes[..48], &narrow[..48]);
        proptest::prop_assert_eq!(&laid.bytes[48..56], &laid.at.saturating_add(56).to_le_bytes()[..]);
        proptest::prop_assert_eq!(laid.back, 48);
        proptest::prop_assert_eq!(laid.shape, Kind::Same(48));
        proptest::prop_assert_eq!(lay(Content::CalcSize(&narrow[..79]), top), Err(Lost::Length));
    }
}

/// 形を答えるメッセージの構造体は型の表にあり、範囲の表は順に並んで重ならない。
#[test]
fn the_shapes_are_in_the_type_table() {
    for message in 0..=0x1_0000 {
        for wparam in [0, 1] {
            if let Lparam::Pointed(kind) = lparam(Sent { message, wparam }) {
                let (narrow, wide) = kind.sizes().unwrap_or_else(|| panic!("{message:#x}"));
                assert!(narrow != 0 && narrow <= wide, "{message:#x}");
            }
        }
    }
    assert!(PLAIN.windows(2).all(|pair| matches!(pair, [(first, last), (next, _)] if first <= last && last < next)));
    assert_eq!(lparam(Sent { message: 0x004E, wparam: 0 }), Lparam::Unknown);
}

proptest::proptest! {
    /// 下の 32 ビットに 0 か符号で広げた語は元の語になり、他は拒む。
    #[test]
    fn a_word_narrows_only_without_loss(value in proptest::prelude::any::<u32>(), high in proptest::prelude::any::<u32>()) {
        proptest::prop_assert_eq!(narrow(u64::from(value)), Ok(value));
        proptest::prop_assert_eq!(narrow(i64::from(value.cast_signed()).cast_unsigned()), Ok(value));
        let negative = value.cast_signed() < 0;
        let wide = u64::from(high) << 32 | u64::from(value);
        proptest::prop_assert_eq!(narrow(wide).is_ok(), high == 0 || (high == u32::MAX && negative));
    }
}

proptest::proptest! {
    /// WM_THEMECHANGED の -1 と 0x80000001 は user32 の形に広げ直し、化ける値は拒み、他の番号は変えない。
    #[test]
    fn the_theme_words_are_read_as_user32_sends_them(message: u64, wparam: u64, lparam: u64) {
        let themed = theme_words(Words { message: 0x031A, wparam: u64::MAX, lparam: 0x8000_0001 });
        proptest::prop_assert_eq!(themed, Ok(Words { message: 0x031A, wparam: u64::from(u32::MAX), lparam: 0xFFFF_FFFF_8000_0001 }));
        let widened = theme_words(Words { message: 0x031A, wparam: u64::from(u32::MAX), lparam });
        proptest::prop_assert!(widened.is_err());
        let words = Words { message, wparam, lparam };
        if message != 0x031A {
            proptest::prop_assert_eq!(theme_words(words), Ok(words));
        }
    }
}
