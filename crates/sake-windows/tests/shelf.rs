//! 本体と葉の DLL の関数の表を合わせた一覧 ([`sake_windows::SHELF`]) が、食い違わず、欠けないこと。

use sake::pe::Symbol;
use sake::win::IN_GUEST;
use sake::win::portable::Class;
use sake_win64::types::{Kind, Value};
use sake::win::api::{Api, Dll, MAX_ARGS, ORDINALS, Widths};
use sake::win::leaf::Shelf;
use sake::win::ole32::com::{Interface, Slot};
use sake_save::{LoadError, read_with, write};
use sake_windows::SHELF;

/// `dll` の、export する関数と export しない入口の全て。
fn every_api(dll: Dll) -> impl Iterator<Item = &'static Api> {
    SHELF.apis(dll).into_iter().chain(SHELF.entries(dll))
}

/// export しない入口は、ゲストが名前で引いても見つからない。
#[test]
fn entries_are_not_exports() {
    for &dll in Dll::ALL {
        for entry in SHELF.entries(dll) {
            assert!(SHELF.entry(dll, entry.name).is_some_and(|got| core::ptr::eq(got, entry)), "{}", entry.name);
            assert!(SHELF.find_symbol(dll, &Symbol::Name(entry.name.to_owned())).is_none(), "{}", entry.name);
        }
    }
    assert!(SHELF.entry(Dll::Comctl32, "FlatProc").is_some());
}

#[test]
fn names_are_unique_within_a_module() {
    for &dll in Dll::ALL {
        let all: Vec<&Api> = every_api(dll).collect();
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
        for api in SHELF.apis(dll) {
            // 32 ビットの import と x64 の呼び出しは、それぞれ自分の幅の行だけを引く。
            let symbol = Symbol::Name(api.name.to_owned());
            let narrow = SHELF.find_symbol(dll, &symbol).map(|got| core::ptr::eq(got, api));
            let wide = SHELF.find_wide(dll, api.name).map(|got| core::ptr::eq(got, api));
            assert_eq!(narrow, (api.widths != Widths::Wide).then_some(true), "{}", api.name);
            assert_eq!(wide, (api.widths != Widths::Narrow).then_some(true), "{}", api.name);
        }
    }
    assert!(SHELF.find(Dll::Kernel32, "NoSuchFunction").is_none());
    assert!(SHELF.find(Dll::User32, "GetTickCount").is_none());
}

/// 保存は DLL とインターフェイスの名前で書くので、名前は DLL の中で一つに決まる。
#[test]
fn every_interface_is_found_where_the_lists_put_it() {
    for &dll in Dll::ALL {
        for &interface in SHELF.interfaces(dll) {
            assert_eq!(interface.module, dll, "{}", interface.name);
            assert_eq!(SHELF.interface(dll, interface.name), Some(interface), "{}", interface.name);
        }
    }
    assert_eq!(SHELF.interface(Dll::Ole32, "IDirect3D9"), None);
}

/// 状態は関数とインターフェイスを名前で書き、読む側の一覧から引く。
#[test]
fn every_api_and_interface_comes_back_from_a_save() {
    for &dll in Dll::ALL {
        for api in every_api(dll) {
            assert!(read_with::<&'static Api>(&write(&api), &[&SHELF]).is_ok_and(|back| core::ptr::eq(back, api)), "{}", api.name);
        }
        for &interface in SHELF.interfaces(dll) {
            assert_eq!(read_with::<&'static Interface>(&write(&interface), &[&SHELF]), Ok(interface), "{}", interface.name);
            // 途中で止まる方法の続きは方法の行の名前で書くので、全ての方法の行が読み戻せる。
            for slot in interface.slots {
                if let Slot::Api(api) = slot {
                    assert!(read_with::<&'static Api>(&write(&api), &[&SHELF]).is_ok_and(|back| back.name == api.name && back.module == dll), "{}", api.name);
                }
            }
        }
    }
}

#[test]
fn an_api_is_written_by_its_names() {
    let api = SHELF.find(Dll::Avrt, "AvSetMmThreadCharacteristicsA");
    let bytes = b"\x04avrt\x1dAvSetMmThreadCharacteristicsA";
    assert_eq!(read_with::<Option<&'static Api>>(&write(&api), &[&SHELF]), Ok(api));
    assert_eq!(api.map(|api| write(&api)).as_deref(), Some(&bytes[..]));
    assert_eq!(read_with::<&'static Api>(bytes, &[&Shelf::BASE]), Err(LoadError::Malformed), "葉の DLL を入れていないビルド");
    assert_eq!(read_with::<&'static Api>(bytes, &[]), Err(LoadError::Unlinked), "一覧を渡していない");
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

/// ゲストの中で動くどの関数も、互換層のその DLL の表には無い (二つの実装が食い違わない)。
#[test]
fn no_userland_function_is_in_the_tables() {
    for (dll, name) in IN_GUEST {
        assert!(!SHELF.apis(dll).is_empty(), "{dll:?} の表が無い");
        assert!(SHELF.find(dll, name).is_none(), "{name} が互換層の {dll:?} の表にもある");
    }
}

include!("../../sake/tests/common/x64sources.rs");

/// ゲストのソースが呼ぶ名前と、呼ぶための番地を名前で引く名前。関数の数だけ全部の行を読み直すと、この試験だけで 20 秒を超える。
fn called_names<'a>(sources: impl Iterator<Item = &'a str>) -> std::collections::BTreeSet<&'a str> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names = std::collections::BTreeSet::new();
    for line in sources.flat_map(str::lines).filter(|line| !line.starts_with("IMPORT")) {
        names.extend(line.match_indices('(').map(|(at, _)| line[..at].rsplit(|c| !word(c)).next().unwrap_or("")));
        if line.contains("GetProcAddress(") || line.contains("found(module,") {
            names.extend(line.split('"').skip(1).step_by(2));
        }
    }
    names
}

#[test]
fn a_call_is_a_whole_name() {
    let names = called_names(["IMPORT int Skipped(void);\nRegOpen(a); p = GetProcAddress(m, \"ByName\");"].into_iter());
    assert!(names.contains("RegOpen") && names.contains("ByName"));
    assert!(!names.contains("Open") && !names.contains("Skipped"));
}

/// export しない入口と、それをウィンドウの手続きに置く関数。入口は名前で呼べないので、置く関数を呼ぶ x64 のゲストが通る。
const INSTALLED_BY: [(Dll, &str, &str); 3] = [(Dll::Sakeshell32, "BrowseDlgProc", "SHBrowseForFolderA"), (Dll::Comctl32, "FlatProc", "InitializeFlatSB"), (Dll::Comctl32, "SubclassProc", "SetWindowSubclass")];

/// 両方の幅の引数を受ける関数は、x64 のゲストが呼ぶ (x64 の呼び出しの道を、実機の記録と比べる試験が通る)。
#[test]
fn every_portable_function_is_called_by_an_x64_guest() {
    let sources = [X64_SOURCES, X64_MEDIA_SOURCES].concat();
    // sake と sakeuser32 の口は、x64 の kernelbase.dll と C の実行時が呼ぶ。
    let kernelbase = include_str!("../../../guest/crt/kernelbase.c");
    let called: Vec<(Dll, &str)> = Dll::ALL.iter().flat_map(|&dll| every_api(dll).map(move |api| (dll, api))).filter(|(_, api)| api.widths != Widths::Narrow).map(|(dll, api)| (dll, api.name)).collect();
    assert!(called.contains(&(Dll::Bcryptprimitives, "ProcessPrng")));
    let everywhere = called_names(sources.iter().copied());
    let kernel = called_names([kernelbase].into_iter());
    for (dll, name) in called {
        let name = INSTALLED_BY.iter().find(|(owner, entry, _)| (*owner, *entry) == (dll, name)).map_or(name, |&(_, _, installer)| installer);
        let own = matches!(dll, Dll::Sake | Dll::Sakeuser32);
        // 名前を export しない関数は、序数の番地を引いて呼ぶ。
        let numbered = || {
            let (_, ordinal, _) = ORDINALS.iter().find(|(owner, _, named)| (*owner, *named) == (dll, name))?;
            let number = format!("(LPCSTR){ordinal})");
            let found = |line: &str| !line.starts_with("IMPORT") && line.contains("GetProcAddress(") && line.contains(&number);
            Some(sources.iter().copied().chain(own.then_some(kernelbase)).any(|text| text.lines().any(found)))
        };
        assert!(everywhere.contains(name) || (own && kernel.contains(name)) || numbered() == Some(true), "x64 のどのゲストも {name} を呼ばない");
    }
}

/// 型情報の表が、幅で形の変わる値を指す番地や小数を答えると言う関数は、型の表で広げられない。処理の関数の 64 ビットの答えをそのまま返す行
/// (`address_answer` か `wide`) にする。両方の幅の行のままにすると、x64 の RAX に答えが置かれない。
#[test]
fn portable_answers_can_be_widened() {
    let mut wrong = Vec::new();
    for &dll in Dll::ALL {
        for api in every_api(dll).filter(|api| api.widths == Widths::Both) {
            let Some(answer) = sake_win64::types::function(dll.name(), api.name).and_then(|function| function.answer) else { continue };
            if sake_win64::call::answer(Some(answer), sake_win64::call::Returned { eax: 0, edx: 0 }).is_none() {
                wrong.push(format!("{}: 答え {answer:?} は広げられない", api.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 両方の幅の行の引数の読み方は、型情報の表の引数の種類と合う。32 ビットの値とハンドルは下の 32 ビットだけを読み、形の決まった番地は
/// 4 GiB より下か、処理の関数が 64 ビットのまま受ける。幅で形の変わる値を指す番地は、処理の関数が 64 ビットのまま受けるときだけ持てる。
#[test]
fn portable_arguments_are_read_as_their_signatures_say() {
    let mut wrong = Vec::new();
    for &dll in Dll::ALL {
        for api in every_api(dll).filter(|api| matches!(api.widths, Widths::Both | Widths::BothAddressAnswer)) {
            let Some(function) = sake_win64::types::function(dll.name(), api.name) else { continue };
            // 型の表は、可変長引数の列を引数に数えない。
            let mut classes = api.classes.to_vec();
            classes.pop_if(|class| *class == Class::VaList);
            if classes.len() != function.params.len() {
                wrong.push(format!("{} の引数の数: 表は {}、型は {}", api.name, function.params.len(), classes.len()));
                continue;
            }
            for (at, (class, value)) in classes.iter().zip(&function.params).enumerate() {
                let fits = match *value {
                    // BLENDFUNCTION と IN_ADDR は 4 バイトの構造体の値で、x64 でもレジスタの下の 32 ビットで渡る。
                    Value::Word | Value::Plain(Kind::Handle | Kind::Struct("BLENDFUNCTION" | "IN_ADDR")) => *class == Class::Low,
                    // 64 ビットの整数は、どちらの幅でも 8 バイト (32 ビットの呼び出しでは二語)。16 バイトの構造体の値 (GUID) は、x64 では写しの番地で渡る。
                    Value::Plain(Kind::Same(8 | 16) | Kind::Signed | Kind::Unsigned | Kind::Function) | Value::Pointed(_) => *class == Class::Full,
                    Value::Plain(Kind::Same(len)) => len <= 4 && *class == Class::Low,
                    Value::Plain(Kind::Pointer | Kind::Opaque) => matches!(class, Class::Address | Class::Full),
                    // 番地一つだけの構造体は、番地そのものとして渡る。
                    Value::Plain(Kind::Struct("MEMORY_MAPPED_VIEW_ADDRESS")) => matches!(class, Class::Address),
                    // COM のオブジェクトの番地。関数の表はプログラムの幅で読む (ole32 の object)。
                    Value::Plain(Kind::Interface) => *class == Class::Address,
                    // 倍精度の小数は、x64 では XMM レジスタかスタックの 8 バイト、32 ビットでは二語。
                    Value::Double => *class == Class::Double,
                    // 単精度の小数は、x64 の呼び出しの初めの四つが XMM レジスタ、32 ビットでは一語。
                    Value::Single => *class == Class::Single,
                    Value::Plain(Kind::OwnSize | Kind::Union | Kind::Struct(_) | Kind::To(_)) => false,
                };
                if !fits {
                    wrong.push(format!("{} の引数 {at}: 表は {value:?}、型は {class:?}", api.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
