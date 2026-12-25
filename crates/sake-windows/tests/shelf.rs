//! 本体と葉の DLL の関数の表を合わせた一覧 ([`sake_windows::SHELF`]) が、食い違わず、欠けないこと。

use sake::pe::Symbol;
use sake::win::IN_GUEST;
use sake::win::api::{Api, Dll, MAX_ARGS, ORDINALS};
use sake::win::leaf::Shelf;
use sake_windows::SHELF;

#[test]
fn names_are_unique_within_a_module() {
    for &dll in Dll::ALL {
        let all: Vec<&Api> = SHELF.tables(dll).iter().flat_map(|apis| apis.iter()).collect();
        for (index, api) in all.iter().enumerate() {
            assert_eq!(api.module, dll, "{} は {dll:?} の表にある", api.name);
            assert!(all.iter().skip(index.saturating_add(1)).all(|other| other.name != api.name), "{}", api.name);
            assert!(usize::from(api.args) <= MAX_ARGS, "{}", api.name);
        }
    }
}

#[test]
fn every_api_is_found_where_the_tables_put_it() {
    for &dll in Dll::ALL {
        for api in SHELF.tables(dll).iter().flat_map(|apis| apis.iter()) {
            let symbol = Symbol::Name(api.name.to_owned());
            assert!(SHELF.find_symbol(dll, &symbol).is_some_and(|got| core::ptr::eq(got, api)), "{}", api.name);
        }
    }
    assert!(SHELF.find(Dll::Kernel32, "NoSuchFunction").is_none());
    assert!(SHELF.find(Dll::User32, "GetTickCount").is_none());
}

#[test]
fn every_ordinal_names_an_api() {
    for &(module, ordinal, name) in ORDINALS {
        assert_eq!(SHELF.find_symbol(module, &Symbol::Ordinal(ordinal)), SHELF.find(module, name), "{module:?} #{ordinal}");
        assert!(SHELF.find(module, name).is_some(), "{module:?}!{name}");
    }
    for (module, ordinal, name) in [(Dll::Comctl32, 17, "InitCommonControls"), (Dll::Dsound, 11, "DirectSoundCreate8"), (Dll::Oleaut32, 418, "OleLoadPicture"), (Dll::Ws2_32, 115, "WSAStartup")] {
        assert!(SHELF.find(module, name).is_some(), "{module:?}!{name}");
        assert_eq!(SHELF.find_symbol(module, &Symbol::Ordinal(ordinal)), SHELF.find(module, name), "{module:?} #{ordinal}");
    }
    assert!(SHELF.find_symbol(Dll::Oleaut32, &Symbol::Ordinal(1)).is_none());
}

/// x64 のプログラムから呼べる関数の一覧の、葉の DLL の行は、どれも表にある (本体の DLL の行は、本体の単体試験が見る)。
#[test]
fn every_wide_row_of_a_leaf_is_in_the_tables() {
    for line in include_str!("../../sake/src/win/win64/apis.tsv").lines() {
        let mut fields = line.split('\t');
        let (Some(module), Some(name)) = (fields.next(), fields.next()) else { panic!("{line}") };
        if let Some(dll) = Dll::named(module).filter(|&dll| Shelf::BASE.tables(dll).is_empty()) {
            assert!(SHELF.find(dll, name).is_some(), "{line}: 32 ビットの実装が無い");
        }
    }
}

/// ゲストの中で動くどの関数も、互換層のその DLL の表には無い (二つの実装が食い違わない)。
#[test]
fn no_userland_function_is_in_the_tables() {
    for (dll, name) in IN_GUEST {
        assert!(!SHELF.tables(dll).is_empty(), "{dll:?} の表が無い");
        assert!(SHELF.find(dll, name).is_none(), "{name} が互換層の {dll:?} の表にもある");
    }
}
