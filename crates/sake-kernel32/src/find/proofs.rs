//! FindFirstFileA の一覧の `.` と `..` (`dot_entries`) と、FindFirstFileEx の引数の扱い (`ex_level`) の性質。Windows 実機との照合は guest/rootfind.c・guest/findfile.c・guest/findex.c の縦断試験。

use crate::find::dot_entries;
use crate::find::ex_level;

/// 根のディレクトリだけが `.` と `..` を持たず、他は二つとも持つ。
#[kani::proof]
#[kani::unwind(1)]
fn find_dot_entries() {
    let root: bool = kani::any();
    assert_eq!(dot_entries(root) == 0, root);
    assert!(dot_entries(root) <= 2);
}

/// 測った探し方と旗だけを受け、面は 0 と 1 だけを知る。
#[kani::proof]
#[kani::unwind(1)]
fn find_ex_levels() {
    let (level, search, filter, flags): (u32, u32, u32, u32) = kani::any();
    match ex_level(level, search, filter, flags) {
        Ok(known) => {
            assert!(search <= 1 && filter == 0 && (flags == 0 || flags == 2));
            assert_eq!(known, level == 0 || level == 1);
        }
        Err(_) => assert!(search > 1 || filter != 0 || (flags != 0 && flags != 2)),
    }
}
