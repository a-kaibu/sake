//! 変換の流れの決まり の証明。Windows 実機との照合は guest/acmstream.c の縦断試験。

use super::plain;

/// 開いていない流れはどの旗でも MMSYSERR_INVALHANDLE、他は旗が 0 のときだけ成功し、0 でなければ MMSYSERR_INVALFLAG。
#[kani::proof]
#[kani::unwind(1)]
fn acm_stream_flags() {
    let (standing, flags): (bool, u32) = (kani::any(), kani::any());
    let expected = if !standing { 5 } else if flags != 0 { 10 } else { 0 };
    assert_eq!(plain(standing, flags), expected);
}
