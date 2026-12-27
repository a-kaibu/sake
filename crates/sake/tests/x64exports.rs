//! x64 の DLL の export の名前 (guest/x64exports.golden と、後から測った guest/x64exportsrt.golden) が、x64 から呼べる関数の表の名前を持ち、32 ビットの版と違う名前を分けることを確かめる。

use sake::win::api::{Dll, ORDINALS, Widths};
use sake_ordered::{BTreeMap, BTreeSet};

use sake_testkit::{X64EXPORTSRT_GOLDEN, X64EXPORTS_GOLDEN};

/// golden の DLL (".dll" を外した名前) ごとの名前。
fn listed() -> Result<BTreeMap<&'static str, BTreeSet<&'static str>>, std::str::Utf8Error> {
    let mut dlls = BTreeMap::new();
    for golden in [X64EXPORTS_GOLDEN, X64EXPORTSRT_GOLDEN] {
        let mut current = "";
        for line in str::from_utf8(golden)?.split("\r\n") {
            if let Some(name) = line.strip_prefix(' ') {
                assert!(dlls.entry(current).or_insert_with(BTreeSet::new).insert(name), "{current} の {name} が二度ある");
            } else if let Some((dll, _)) = line.split_once(".dll ") {
                current = dll;
            }
        }
    }
    Ok(dlls)
}

/// 名前の無い序数の関数は export の名前に無い (有る無しは guest/x64proc.golden の ordinal.*)。
fn nameless(dll: Dll, name: &str) -> bool {
    ORDINALS.iter().any(|(of, _, listed)| *of == dll && *listed == name)
}

#[test]
fn every_wide_function_is_exported_by_the_x64_dlls() {
    let dlls = listed().unwrap();
    for line in include_str!("../src/win/win64/apis.tsv").lines() {
        let mut columns = line.split('\t');
        let (module, name) = (columns.next().unwrap(), columns.next().unwrap());
        assert!(module == "sake" || Dll::named(module).is_some_and(|dll| nameless(dll, name)) || dlls.get(module).is_some_and(|names| names.contains(name)), "x64 の {module}.dll は {name} を export しない");
    }
    let kernel32 = dlls.get("kernel32").expect("kernel32 の export が無い");
    assert!(kernel32.contains("RtlVirtualUnwind") && !kernel32.contains("InterlockedIncrement"));
}

#[test]
fn every_function_an_x64_program_calls_directly_is_exported_by_the_x64_dlls() {
    let dlls = listed().unwrap();
    for &dll in Dll::ALL {
        for api in sake_windows::SHELF.apis(dll).into_iter().filter(|api| api.widths != Widths::Narrow) {
            // sake の DLL は Windows に無い (測った export の名前も無い)。
            assert!(dll == Dll::Sake || nameless(dll, api.name) || dlls.get(dll.name()).is_some_and(|names| names.contains(api.name)), "x64 の {}.dll は {} を export しない", dll.name(), api.name);
        }
    }
}
