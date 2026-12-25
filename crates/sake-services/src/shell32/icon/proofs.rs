//! ExtractIconA の番号の Kani の検証。

use super::{SystemIcon, own_icon, system_icon};
use crate::shell32::cases::Shell32Case;

/// 実行ファイル自身のアイコンは番号 0 だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn shell_extracts_own_first_icon() {
    let index: u32 = kani::any();
    assert_eq!(own_icon(index), if index == 0 { Ok(()) } else { Err(Shell32Case::ExtractIconIndex) });
}

/// 受けるのは測った -3 と -31999 だけで、アイコンがあるのは -3。
#[kani::proof]
#[kani::unwind(1)]
fn shell_system_icon() {
    let index: u32 = kani::any();
    let found = system_icon(index);
    assert_eq!(found == Ok(SystemIcon::Folder), index == 0xFFFF_FFFD);
    assert_eq!(found == Ok(SystemIcon::Absent), index == 0xFFFF_8301);
    assert_eq!(found.is_ok(), index == 0xFFFF_FFFD || index == 0xFFFF_8301);
}
