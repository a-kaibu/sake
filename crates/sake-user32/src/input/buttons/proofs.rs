//! SwapMouseButton の答え (`swapped_before`) の性質。Windows 実機との照合は guest/swapbutton.c の縦断試験。

use super::swapped_before;

/// FALSE だけを受けて前の状態 0 を返し、他の全ての値は測っていない形として断る。
#[kani::proof]
#[kani::unwind(1)]
fn user_swap_mouse_button() {
    let swap: u32 = kani::any();
    assert_eq!(swapped_before(swap), if swap == 0 { Some(0) } else { None });
}
