//! MCI の WAVE の装置の番号の証明。Windows 実機との照合は guest/mciwave.c の縦断試験。

use super::stream;

/// 音の流れは番号ごとに違い、HWAVEOUT (奇数) とも DirectSound のバッファ (16 の倍数) とも重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_streams() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    kani::assume(one < 0x1000_0000 && other < 0x1000_0000);
    assert_eq!(stream(one).0 & 15, 2);
    assert!(one == other || stream(one).0 != stream(other).0);
}
