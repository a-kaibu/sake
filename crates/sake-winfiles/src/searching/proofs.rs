//! FindFirstFileA の一覧の `.` と `..` (`dot_entries`) と、FindFirstFileEx の引数の扱い (`ex_level`) の性質。Windows 実機との照合は guest/rootfind.c・guest/findfile.c・guest/findex.c の縦断試験。

use sake_winapi::error::INVALID_HANDLE_VALUE;

use super::finds::{FIRST_HANDLE, HANDLE_STEP, given};
use super::{dot_entries, ex_level};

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

/// 渡した検索のハンドルは次に渡す番号より小さく、次に渡す番号と INVALID_HANDLE_VALUE は渡したことのない値。
#[kani::proof]
#[kani::unwind(1)]
fn find_handles_given() {
    let count: u32 = kani::any();
    let handle: u32 = kani::any();
    // 表は、足してあふれない番号だけを次に渡す番号にする。
    let Some(next) = count.checked_mul(HANDLE_STEP).and_then(|offset| FIRST_HANDLE.checked_add(offset)) else { return };
    if given(handle, next) {
        assert!(handle >= FIRST_HANDLE && handle < next);
        assert_eq!((handle - FIRST_HANDLE) % HANDLE_STEP, 0);
    }
    assert!(!given(next, next));
    assert!(!given(INVALID_HANDLE_VALUE, next));
    if count > 0 {
        assert!(given(next - HANDLE_STEP, next));
    }
}
