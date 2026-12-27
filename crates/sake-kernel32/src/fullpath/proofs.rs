//! 完全な名前の部分の規則 (`upper`・`inner_len`・`last_len`) の性質。名前の全体と Windows 実機との照合は guest/fullpathw.c の縦断試験。

use crate::fullpath::inner_len;
use crate::fullpath::last_len;
use crate::fullpath::upper;
use sake::win::kernel32::path::DOT;
use sake::win::kernel32::path::SPACE;

/// ドライブの字は a から z だけを大文字にする。途中の部分は、前が点でない終わりの点を一つだけ落とす。終わりの部分は、残りが点と空白
/// だけになる一番短い長さを残す。
#[kani::proof]
#[kani::unwind(6)]
fn full_path_parts() {
    let unit: u16 = kani::any();
    let small = unit >= 0x61 && unit <= 0x7A;
    assert_eq!(upper(unit), if small { unit - 0x20 } else { unit });
    let part: [u16; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= part.len());
    let part = &part[..len];
    let one_dot = len >= 2 && part[len - 1] == DOT && part[len - 2] != DOT;
    assert_eq!(inner_len(part), if one_dot { len - 1 } else { len });
    let kept = last_len(part);
    assert!(kept <= len);
    assert!(part[kept..].iter().all(|unit| *unit == DOT || *unit == SPACE));
    assert!(kept == 0 || (part[kept - 1] != DOT && part[kept - 1] != SPACE));
}
