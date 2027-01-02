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

/// wglGetProcAddress だけが番地を返す拡張の関数は export の名前に無い (番地の有無は guest/gl2call*.golden)。
fn looked_up(dll: Dll, name: &str) -> bool {
    dll == Dll::Opengl32 && sake_opengl32::ENTRIES.iter().any(|api| api.name == name)
}

/// 名前の無い序数の関数は export の名前に無い (有る無しは guest/x64proc.golden の ordinal.*)。
fn nameless(dll: Dll, name: &str) -> bool {
    ORDINALS.iter().any(|(of, _, listed)| *of == dll && *listed == name)
}

#[test]
fn every_function_an_x64_program_calls_directly_is_exported_by_the_x64_dlls() {
    let dlls = listed().unwrap();
    let kernel32 = dlls.get("kernel32").expect("kernel32 の export が無い");
    assert!(kernel32.contains("RtlVirtualUnwind") && !kernel32.contains("InterlockedIncrement"));
    for &dll in Dll::ALL {
        for api in sake_windows::SHELF.apis(dll).into_iter().filter(|api| api.widths != Widths::Narrow) {
            // sake の DLL は Windows に無い (測った export の名前も無い)。
            assert!(matches!(dll, Dll::Sake | Dll::Sakeuser32 | Dll::Sakeshell32) || nameless(dll, api.name) || looked_up(dll, api.name) || dlls.get(dll.name()).is_some_and(|names| names.contains(api.name)), "x64 の {}.dll は {} を export しない", dll.name(), api.name);
        }
    }
}
