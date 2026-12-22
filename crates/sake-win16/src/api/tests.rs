//! API の番号の表の試験。

use super::{TABLE, named, numbered, row};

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
