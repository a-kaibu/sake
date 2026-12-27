//! ファイルを裏にする写像の大きさ。Windows との照合は guest/filemapro.c の縦断試験。

use crate::mapping::backed::Cut;
use crate::mapping::backed::Extent;
use crate::mapping::backed::cut;
use crate::mapping::backed::extent;

/// 決まった大きさは 0 でなくファイルの中に収まり、指定があれば指定どおり。
#[kani::proof]
#[kani::unwind(1)]
fn backed_extents_stay_inside_the_file() {
    let (file, asked): (u64, u64) = (kani::any(), kani::any());
    match extent(file, asked) {
        Extent::Valid(len) => {
            let len = u64::from(len);
            assert!(len != 0 && len <= file && (asked == 0 || asked == len) && (asked != 0 || file == len));
        }
        Extent::Refused(_) => assert!(asked > file || (file == 0 && asked == 0)),
        Extent::Unsupported(_) => assert!(asked <= file && file >= 1 << 32),
    }
}

/// 写像の見せる所を失う切り詰めは必ず拒み、縮めない変更は必ず許す。
#[kani::proof]
#[kani::unwind(1)]
fn mapped_files_are_not_cut() {
    let (held, file, len): (Option<u32>, u64, u64) = (kani::any(), kani::any(), kani::any());
    match cut(held, file, len) {
        Cut::Free => assert!(held.is_none() || len >= file),
        Cut::Refused => assert!(len < file && held.is_some_and(|held| len < u64::from(held))),
        Cut::Unmeasured => assert!(len < file && held.is_some_and(|held| len >= u64::from(held))),
    }
}
