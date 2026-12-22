//! 画面のハンドルの DPI の答え (`of_monitor`) の性質。Windows 実機との照合は guest/deskname.c の縦断試験。

use super::{E_HANDLE, PRIMARY, of_monitor};

/// 主画面のハンドルだけが横も縦も 96 で、他の全ての値は E_HANDLE。
#[kani::proof]
#[kani::unwind(1)]
fn dpi_of_monitors() {
    let monitor: u32 = kani::any();
    match of_monitor(monitor) {
        Ok([x, y]) => assert!(monitor == PRIMARY && x == 96 && y == 96),
        Err(error) => assert!(monitor != PRIMARY && error == E_HANDLE),
    }
}
