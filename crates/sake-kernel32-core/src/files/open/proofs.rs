//! CreateFile の引数の判定の性質。

use super::{Asked, marks_after, plain_attributes, refused, rights, undeletable};
use crate::files::attributes::{Attributes, Marks};

/// 扱うのは 0 と、測った属性・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED・FILE_FLAG_DELETE_ON_CLOSE・FILE_FLAG_BACKUP_SEMANTICS・FILE_FLAG_OPEN_REPARSE_POINT だけを組み合わせた旗。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_hint_flags() {
    let flags: u32 = kani::any();
    assert_eq!(plain_attributes(flags), flags & !(0x39F7 | 0x0800_0000 | 0x1000_0000 | 0x4000_0000 | 0x8000_0000 | 0x0400_0000 | 0x0200_0000 | 0x0020_0000) == 0);
    assert!(plain_attributes(0) && plain_attributes(0x80) && plain_attributes(0x0800_0000) && plain_attributes(0x120) && plain_attributes(0x180) && plain_attributes(0x7) && plain_attributes(0x8000_0080) && plain_attributes(0x4000_0080));
    assert!(!plain_attributes(0x4000) && !plain_attributes(0x8) && !plain_attributes(0x200) && !plain_attributes(0x400));
}

/// 前に無かったファイルは渡した属性で作った印、CREATE_ALWAYS (2) で開いたファイルは前の印に足した印、TRUNCATE_EXISTING (5) は
/// 前の印に ARCHIVE を足した印になり、他は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_replaces_attributes() {
    let existed: bool = kani::any();
    let how: u32 = kani::any();
    let flags: u32 = kani::any();
    let bits: u32 = kani::any();
    let before = Attributes::set(bits);
    let after = marks_after(Some(Marks::File(before)), existed, Asked { how: how, flags: flags });
    if !existed {
        assert_eq!(after, Some(Attributes::created(flags)));
    } else if how == 2 {
        assert_eq!(after, Some(before.recreated(flags)));
    } else if how == 5 {
        assert_eq!(after, Some(before.archived()));
    } else {
        assert_eq!(after, None);
    }
    if existed && how == 2 {
        assert_eq!(marks_after(None, true, Asked { how: 2, flags: flags }), Some(Attributes::FRESH_FILE.recreated(flags)));
    }
}

/// 属性で拒むのは、CREATE_NEW (1) の他で開き、覚えた印が READONLY で書くか置き換えるとき、HIDDEN・SYSTEM を渡さずに CREATE_ALWAYS で開くときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_refuses_marked_files() {
    let bits: u32 = kani::any();
    let write: bool = kani::any();
    let how: u32 = kani::any();
    let flags: u32 = kani::any();
    let marks = Attributes::set(bits);
    let readonly = bits & 1 != 0;
    let hidden_missing = bits & 6 & !flags != 0;
    let expected = (how != 1 && readonly && (write || how == 2 || how == 5)) || (how == 2 && hidden_missing);
    assert_eq!(refused(Some(Marks::File(marks)), write, Asked { how, flags }), expected);
    assert!(!refused(None, write, Asked { how, flags }));
    assert!(!refused(Some(Marks::Directory(marks)), write, Asked { how, flags }));
}

/// 受け取る権利は、測った権利だけを組み合わせ、追記の権利に書く権利が付くもの。閉じると消えるなら、いつも消す権利を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_rights() {
    let access: u32 = kani::any();
    let vanishes: bool = kani::any();
    let has = |bits: u32| access & bits != 0;
    let all = has(0x1000_0000);
    let write = all || has(0x4000_0000) || has(0x2);
    let given = rights(access, vanishes);
    assert_eq!(given.is_none(), access & !0xD01F_019F != 0 || (has(0x4) && !write));
    if let Some(given) = given {
        assert_eq!((given.read, given.write), (all || has(0x8000_0000) || has(0x1), write));
        assert_eq!((given.delete, given.attributes), (vanishes || all || has(0x1_0000), all || has(0x4000_0000) || has(0x100)));
        assert_eq!(given.security.read_control, has(0x2_0000 | 0xD000_0000));
        assert_eq!((given.security.write_dac, given.security.write_owner), (all || has(0x4_0000), all || has(0x8_0000)));
    }
}

/// 閉じると消えるファイルを読み取り専用のために拒むのは、在る読み取り専用のファイルを CREATE_NEW (1) の他で開くか、読み取り専用の属性を
/// 渡して、無いファイルを作る (1・2・4) とき。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_vanishing_readonly() {
    let (bits, flags): (u32, u32) = (kani::any(), kani::any());
    let missing: bool = kani::any();
    let how: u32 = kani::any();
    kani::assume(1 <= how && how <= 5);
    let makes = missing && (how == 1 || how == 2 || how == 4);
    let expected = (!missing && how != 1 && bits & 1 != 0) || (makes && flags & 1 != 0);
    assert_eq!(undeletable(Some(Marks::File(Attributes::set(bits))), missing, Asked { how, flags }), expected);
}
