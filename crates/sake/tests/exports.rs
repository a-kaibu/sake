//! Windows 実機の DLL の export の名前 (guest/exports.golden) と、互換層の関数の表を突き合わせる。
//! 表に置く関数は、実機の同じ DLL が export する名前でなければならない (実機に無い名前を互換層が作らない)。

use sake::win::api::Dll;
use sake_testkit::EXPORTS_GOLDEN;
use std::collections::{BTreeMap, BTreeSet};

/// golden を DLL ごとの名前の集まりに分ける。
fn exported() -> BTreeMap<String, BTreeSet<String>> {
    let text = std::str::from_utf8(EXPORTS_GOLDEN).unwrap();
    let mut by_dll = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.split("\r\n") {
        if let Some(name) = line.strip_prefix(' ') {
            by_dll.entry(current.clone().unwrap()).or_insert_with(BTreeSet::new).insert(name.to_owned());
        } else if let Some((dll, _)) = line.split_once(' ') {
            current = Some(dll.to_owned());
        }
    }
    by_dll
}

#[test]
fn every_table_function_is_exported_by_windows() {
    let by_dll = exported();
    assert!(by_dll.contains_key("kernel32.dll"), "golden に kernel32.dll が無い");
    for dll in Dll::ALL {
        let Some(names) = by_dll.get(&format!("{}.dll", dll.name())) else { continue };
        for table in dll.tables() {
            for api in *table {
                assert!(names.contains(api.name), "{}.dll の {} は Windows の export に無い", dll.name(), api.name);
            }
        }
    }
}
