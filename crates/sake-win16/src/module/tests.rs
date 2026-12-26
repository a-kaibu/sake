use proptest::prelude::{prop_assert_eq, proptest};

use super::{Module, Named};

fn castle() -> Module {
    Module { handle: 0x27, name: b"CASTLE".to_vec(), path: br"C:\GAMES\CASTLE1.EXE".to_vec() }
}

#[test]
fn a_name_finds_the_module_or_its_file() {
    let module = castle();
    for query in [&b"Castle"[..], b"castle1.exe", br"c:\games\castle1.exe", br"D:\CASTLE1.EXE"] {
        assert_eq!(module.named(query), Named::Own, "{query:?}");
    }
    for query in [&b"KERNEL"[..], b"user.exe", b"gdi"] {
        assert_eq!(module.named(query), Named::System, "{query:?}");
    }
    for query in [&b"Status"[..], b"CASTLE1", b"castle.exe", b""] {
        assert_eq!(module.named(query), Named::Absent, "{query:?}");
    }
}

proptest! {
    /// 大文字と小文字は結果を変えない。
    #[test]
    fn letter_case_does_not_matter(query in "[A-Za-z0-9.]{0,12}") {
        let module = castle();
        prop_assert_eq!(module.named(query.to_ascii_uppercase().as_bytes()), module.named(query.to_ascii_lowercase().as_bytes()));
    }
}
