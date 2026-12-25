//! 変換の流れの決まり の証明。Windows 実機との照合は guest/acmstream.c の縦断試験。

use super::{Buffers, listens, plain};

/// 用意した頭は、番地が同じで、元も先も増えず、先を後から空にしていないときだけ変換できる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_prepared_buffers() {
    let before = Buffers { source: kani::any(), given: kani::any(), target: kani::any(), room: kani::any() };
    let now = Buffers { source: kani::any(), given: kani::any(), target: kani::any(), room: kani::any() };
    let same = before.source == now.source && before.target == now.target;
    let fits = now.given <= before.given && now.room <= before.room && !(now.room == 0 && before.room > 0);
    assert_eq!(before.hold(&now), same && fits);
}

/// 開いていない流れはどの旗でも MMSYSERR_INVALHANDLE、他は旗が 0 のときだけ成功し、0 でなければ MMSYSERR_INVALFLAG。
#[kani::proof]
#[kani::unwind(1)]
fn acm_stream_flags() {
    let (standing, flags): (bool, u32) = (kani::any(), kani::any());
    let expected = if !standing { 5 } else if flags != 0 { 10 } else { 0 };
    assert_eq!(plain(standing, flags), expected);
}

/// ウィンドウと関数の受け手は NULL を渡せず、同期の流れには受け手の番地も値も渡せない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_stream_listeners() {
    let (callback, instance, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let kind = flags >> 16 & 7;
    let refused = (callback == 0 && (kind == 1 || kind == 3)) || (flags & 2 == 0 && (callback | instance) != 0);
    assert_eq!(listens(callback, instance, flags), !refused);
}
