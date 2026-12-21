//! 属性の印の作り方 (どの立つ所を残すか) と、GetFileAttributesA の答えの性質。Windows との照合は guest/fileattr.c の縦断試験。

use super::{ARCHIVE, Attributes, DIRECTORY, Marks, NORMAL, SETTABLE};

/// どの作り方でも印は `SETTABLE` の中にあり、作ったファイル・置き換えたファイル・移した先は ARCHIVE を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn attributes_keep_only_settable_bits() {
    let bits: u32 = kani::any();
    let before: u32 = kani::any();
    let set = Attributes::set(bits);
    assert_eq!(set.0 & !SETTABLE, 0);
    assert_eq!(set.0, bits & SETTABLE);
    let created = Attributes::created(bits);
    assert_eq!(created.0 & !SETTABLE, 0);
    assert!(created.any(ARCHIVE));
    let recreated = Attributes::set(before).recreated(bits);
    assert_eq!(recreated.0 & !SETTABLE, 0);
    assert_eq!(recreated.0 & before & SETTABLE, before & SETTABLE);
    assert!(recreated.any(ARCHIVE));
    assert!(Attributes::set(before).archived().any(ARCHIVE));
    assert_eq!(Marks::file_or(Some(Marks::File(set)), created), set);
    assert_eq!(Marks::file_or(Some(Marks::Directory(set)), created), created);
    assert_eq!(Marks::file_or(None, created), created);
    assert_eq!(Marks::File(set).is_fresh(), set == Attributes::FRESH_FILE);
    assert_eq!(Marks::Directory(set).is_fresh(), set == Attributes::FRESH_DIRECTORY);
}

/// ファイルの答えは印が無いときだけ NORMAL で、NORMAL と他の印は並ばない。ディレクトリの答えはいつも DIRECTORY を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn attributes_show_normal_only_alone() {
    let bits: u32 = kani::any();
    let marks = Attributes::set(bits);
    let shown = marks.file_bits();
    assert_eq!(shown == NORMAL, bits & SETTABLE == 0);
    assert_eq!(shown & NORMAL != 0, shown == NORMAL);
    assert_eq!(shown & DIRECTORY, 0);
    assert_ne!(marks.directory_bits() & DIRECTORY, 0);
    assert_eq!(marks.directory_bits() & NORMAL, 0);
}
