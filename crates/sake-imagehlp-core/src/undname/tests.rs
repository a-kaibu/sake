//! 戻し方の性質。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::api::{undecorate_symbol_name, undecorate_symbol_name_w};
use super::{undecorate, undname};

/// 型の修飾と、その読める形。指し直しを持たない。
fn types() -> impl Strategy<Value = (String, String)> {
    let leaf = prop_oneof![
        Just(("H".to_owned(), "int".to_owned())),
        Just(("D".to_owned(), "char".to_owned())),
        Just(("_N".to_owned(), "bool".to_owned())),
        Just(("N".to_owned(), "double".to_owned())),
        "[a-z][a-z0-9_]{0,6}".prop_map(|name| (format!("U{name}@@"), format!("struct {name}"))),
    ];
    leaf.prop_recursive(4, 16, 2, |inner| {
        prop_oneof![
            inner.clone().prop_map(|(mangled, plain)| (format!("PA{mangled}"), format!("{plain} *"))),
            inner.prop_map(|(mangled, plain)| (format!("PB{mangled}"), format!("{plain} const *"))),
        ]
    })
}

proptest! {
    /// 型を並べて作った修飾名は、その型のとおりに戻る。
    #[test]
    fn a_parameter_of_any_type_comes_back(name in "[a-z][a-z0-9_]{0,8}", (mangled, plain) in types()) {
        let symbol = format!("?{name}@@YAX{mangled}@Z");
        let expected = format!("void __cdecl {name}({plain})");
        prop_assert_eq!(undname(symbol.as_bytes(), 0), Some(expected.into_bytes()));
    }

    /// 戻せない名前は、そのまま返る。
    #[test]
    fn an_unknown_name_is_itself(name in "[a-z][a-z.]{0,20}", flags in 0_u32..0x4000) {
        let out = undecorate(name.as_bytes(), flags);
        prop_assert!(undname(name.as_bytes(), flags).is_some() || out == name.as_bytes());
    }

    /// どんな並びでも止まって答える。
    #[test]
    fn any_bytes_are_answered(bytes in "[?@$A-Z0-9_a-z<> ]{0,60}", flags in 0_u32..0x4000) {
        let out = undecorate(bytes.as_bytes(), flags);
        prop_assert!(!out.is_empty());
    }
}

/// テンプレートがテンプレートを名指し続ける名前は、ホストのスタックを使い切らずに断る。長すぎる引数の並びも断る。
#[test]
fn deep_and_long_names_are_refused() {
    let deep = format!("?x@@3V{}@A", "?$A@$1?".repeat(200_000));
    assert_eq!(undname(deep.as_bytes(), 0), None);
    let long = format!("?x@@3V?$A@{}@@A", "H".repeat(20_000));
    assert_eq!(undname(long.as_bytes(), 0), None);
    let fine = format!("?x@@3V?$A@{}@@A", "H".repeat(1000));
    assert!(undname(fine.as_bytes(), 0).is_some());
}

proptest! {
    /// 入れ物の字の数より 2 少ない字まで書き、書いた字の数を返し、その後ろは触れない。
    #[test]
    fn the_room_bounds_what_is_written(name in "[a-z][a-z0-9_]{0,12}", room in 1_u32..40) {
        let symbol = format!("?{name}@@YAXXZ");
        let (from, to) = (0x100_u32, 0x200_u32);
        let mut memory: BTreeMap<u32, u8> = (from..from.saturating_add(0x40)).map(|at| (at, 0)).chain((to..to.saturating_add(0x80)).map(|at| (at, 0xee))).collect();
        memory.extend((from..).zip(symbol.bytes()));
        let answer = undecorate_symbol_name(Guest::sole(&mut memory), (Va::new(from), Va::new(to), Capacity(room), Flags(0)));
        let mut plain = format!("void __cdecl {name}(void)").into_bytes();
        plain.truncate(sake_num::host_len(room.saturating_sub(2)));
        prop_assert_eq!(answer, Ok(Answer::new(sake_num::len32(plain.len()).absent(Absent::OutOfRange, u32::MAX))));
        let written = Guest::sole(&mut memory).c_string(Va::new(to), 0x80).ok().flatten();
        prop_assert_eq!(written, Some(plain.clone()));
        let after = to.saturating_add(sake_num::len32(plain.len()).absent(Absent::OutOfRange, u32::MAX)).saturating_add(1);
        prop_assert_eq!(memory.get(&after), Some(&0xee));
    }
}

proptest! {
    /// W は同じ字を UTF-16 で、入れ物の字の数より 1 少ない字まで書く。
    #[test]
    fn the_wide_call_writes_utf16(name in "[a-z][a-z0-9_]{0,12}", room in 1_u32..40) {
        let symbol = format!("?{name}@@YAXXZ");
        let (from, to) = (0x100_u32, 0x200_u32);
        let mut memory: BTreeMap<u32, u8> = (from..from.saturating_add(0x80)).chain(to..to.saturating_add(0x100)).map(|at| (at, 0)).collect();
        memory.extend((from..).zip(symbol.encode_utf16().flat_map(u16::to_le_bytes)));
        let answer = undecorate_symbol_name_w(Guest::sole(&mut memory), (Va::new(from), Va::new(to), Capacity(room), Flags(0)));
        let mut plain: Vec<u16> = format!("void __cdecl {name}(void)").encode_utf16().collect();
        plain.truncate(sake_num::host_len(room.saturating_sub(1)));
        prop_assert_eq!(answer, Ok(Answer::new(sake_num::len32(plain.len()).absent(Absent::OutOfRange, u32::MAX))));
        let written = Guest::sole(&mut memory).wide_string(Va::new(to), 0x80).ok().flatten();
        prop_assert_eq!(written, Some(plain));
    }
}
