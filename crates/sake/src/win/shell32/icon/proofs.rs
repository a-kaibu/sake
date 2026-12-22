//! ExtractIconA の受ける問いの証明。Windows 実機との照合は guest/dxutwin.c の縦断試験。

use super::extractable;
use crate::win::cases::Shell32Case;

/// 答えるのは実行ファイル自身の番号 0 だけで、番号の拒みがファイルの拒みより先。
#[kani::proof]
#[kani::unwind(1)]
fn shell_extracts_own_first_icon() {
    let (index, own): (u32, bool) = (kani::any(), kani::any());
    let answer = extractable(index, own);
    assert_eq!(answer.is_ok(), index == 0 && own);
    assert_eq!(answer == Err(Shell32Case::ExtractIconIndex), index != 0);
}
