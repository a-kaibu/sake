//! 標準のハンドルの順番 ([`std_slot`]) の性質。Windows 実機との照合は guest/pipe.c の縦断試験。

use super::{STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, std_slot};

/// どの番号でも、三つの番号だけが並びの中の順番を持ち、違う番号の順番は重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn standard_handles_are_kept_apart() {
    let which: u32 = kani::any();
    let other: u32 = kani::any();
    let known = which == STD_INPUT_HANDLE || which == STD_OUTPUT_HANDLE || which == STD_ERROR_HANDLE;
    match std_slot(which) {
        Some(slot) => assert!(known && slot < 3 && (which == other) == (std_slot(other) == Some(slot))),
        None => assert!(!known),
    }
}
