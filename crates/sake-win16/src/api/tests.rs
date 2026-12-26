//! API の番号の表の試験。

use proptest::prelude::*;

use super::{TABLE, is_module, named, numbered, row};

#[test]
fn the_table_is_sorted_and_whole() {
    let rows: Vec<_> = TABLE.lines().map(|line| row(line).unwrap()).collect();
    assert_eq!(rows.len(), 1250);
    for pair in rows.windows(2) {
        assert!((pair[0].module, pair[0].ordinal) < (pair[1].module, pair[1].ordinal), "{pair:?}");
    }
    assert_eq!(row("USER\t1"), None);
    assert_eq!(row("USER\tx\tMESSAGEBOX"), None);
}

#[test]
fn numbers_and_names_find_each_other() {
    for listed in TABLE.lines().map(|line| row(line).unwrap()) {
        let (module, name) = (listed.module.to_ascii_lowercase(), listed.name.to_ascii_lowercase());
        assert_eq!(numbered(module.as_bytes(), listed.ordinal), Some(listed));
        assert_eq!(named(module.as_bytes(), name.as_bytes()), Some(listed));
    }
    // Windows の SDK の文書と実行ファイルでよく知られた番号。
    for (module, ordinal, name) in [("KERNEL", 91, "INITTASK"), ("USER", 1, "MESSAGEBOX"), ("USER", 5, "INITAPP"), ("GDI", 34, "BITBLT"), ("MMSYSTEM", 2, "SNDPLAYSOUND"), ("KERNEL", 114, "__AHINCR")] {
        assert_eq!(numbered(module.as_bytes(), ordinal).unwrap().name, name);
    }
    assert_eq!(numbered(b"USER", 0), None);
    assert_eq!(numbered(b"SKI", 1), None);
    assert_eq!(named(b"GDI", b"MESSAGEBOX"), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 番号と名前は同じ行を引き、大文字と小文字は分けず、行の無いモジュールは何も答えない。
    #[test]
    fn a_number_and_a_name_give_one_row(at in 0..1250_usize, near in 0..1000_u16, lower: bool, other in "[A-Z]{1,8}") {
        let Some(listed) = TABLE.lines().nth(at).and_then(row) else { return Err(TestCaseError::fail("行が無い")) };
        let module = if lower { listed.module.to_ascii_lowercase() } else { listed.module.to_owned() };
        prop_assert!(is_module(module.as_bytes()));
        prop_assert!(!is_module(module.get(1..).unwrap_or_default().as_bytes()));
        for ordinal in [listed.ordinal, near] {
            let found = numbered(module.as_bytes(), ordinal);
            prop_assert!(found.is_some() || ordinal == near);
            if let Some(found) = found {
                prop_assert_eq!((found.module, found.ordinal), (listed.module, ordinal));
                prop_assert_eq!(named(module.as_bytes(), found.name.as_bytes()), Some(found));
            }
        }
        let known = TABLE.lines().filter_map(row).any(|listed| listed.module == other);
        prop_assert_eq!(is_module(other.as_bytes()), known);
        prop_assert!(known || numbered(other.as_bytes(), listed.ordinal).is_none());
    }
}
