//! MCI の WAVE の装置の番号の証明。Windows 実機との照合は guest/mciwave.c の縦断試験。

use super::{WideBuffer, mci_stream};

/// 音の流れは番号ごとに違い、HWAVEOUT (奇数) とも DirectSound のバッファ (16 の倍数) とも重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_streams() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    kani::assume(one < 0x1000_0000 && other < 0x1000_0000);
    assert_eq!(mci_stream(one) & 15, 2);
    assert!(one == other || mci_stream(one) != mci_stream(other));
}

/// 最後の文字は番号の 2 倍だけ先。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_wide_buffer_ends() {
    let (at, last): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(WideBuffer { at, last }.last_at(), at.wrapping_add(last.wrapping_add(last)));
}
