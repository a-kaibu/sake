//! 画面のハンドルの DPI の答えの性質。Windows 実機との照合は guest/deskname.c の縦断試験。

use sake_winapi::args::Hmonitor;

use super::{E_HANDLE, PRIMARY, of_monitor};

/// 主画面のハンドルだけが 96 で、他の全ての値は E_HANDLE。
#[kani::proof]
#[kani::unwind(1)]
fn dpi_of_monitors() {
    let monitor: u32 = kani::any();
    match of_monitor(Hmonitor(monitor)) {
        Ok(dpi) => assert!(monitor == PRIMARY && dpi == 96),
        Err(error) => assert!(monitor != PRIMARY && error == E_HANDLE),
    }
}
