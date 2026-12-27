//! 覚えて答える設定の値の決まりの証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use crate::settings::NO_ALIGNMENT_FAULT;
use crate::settings::combined;
use crate::settings::granted;
use crate::settings::Held;
use sake::win::error::WinError;

/// 全ての前の値と渡した値で、新しいエラーモードは渡したビットを全て含み、他に加わるのは降りないビットだけ。二度目の同じ値では変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn process_error_modes() {
    let before: u32 = kani::any();
    let asked: u32 = kani::any();
    let after = combined(before, asked);
    assert!(after & asked == asked);
    assert!(after & !asked == before & !asked & NO_ALIGNMENT_FAULT);
    assert!(combined(after, asked) == after);
}

/// 全ての権利の組で、求める権利のどれかを持つハンドルだけが使え、持たなければ ERROR_ACCESS_DENIED。
#[kani::proof]
#[kani::unwind(1)]
fn handle_rights() {
    let access: u32 = kani::any();
    let right: u32 = kani::any();
    let shift: u32 = kani::any();
    kani::assume(shift < 32);
    let result = granted(Held(access), right);
    if (access >> shift) & (right >> shift) & 1 == 1 {
        assert!(result == Ok(()));
    }
    assert!(result == Ok(()) || result == Err(WinError::ACCESS_DENIED));
    assert!(granted(Held(access), 0).is_err());
}
