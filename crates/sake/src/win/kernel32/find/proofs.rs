//! FindFirstFileA の一覧の `.` と `..` (`dot_entries`) の性質。Windows 実機との照合は guest/rootfind.c・guest/findfile.c の縦断試験。

use super::dot_entries;

/// 根のディレクトリだけが `.` と `..` を持たず、他は二つとも持つ。
#[kani::proof]
#[kani::unwind(1)]
fn find_dot_entries() {
    let root: bool = kani::any();
    assert_eq!(dot_entries(root) == 0, root);
    assert!(dot_entries(root) <= 2);
}
