//! 名前の時刻の検査。表の動きは tests/files.rs の模型、Windows 実機との照合は guest/filetimes.c の縦断試験。

use super::{Left, Stamp, TUNNEL};

/// 触れた時刻は、作った時刻と書いた時刻のどちらより前でもなく、そのどちらか。
#[kani::proof]
#[kani::unwind(1)]
fn stamp_access_time() {
    let stamp = Stamp { created: kani::any(), written: kani::any(), number: kani::any() };
    let accessed = stamp.accessed();
    assert!(accessed >= stamp.created && accessed >= stamp.written);
    assert!(accessed == stamp.created || accessed == stamp.written);
}

/// 空いた名前の作った時刻は、空いてから 15 秒ちょうどまで継ぎ、それを過ぎたら継がない。
#[kani::proof]
#[kani::unwind(1)]
fn stamp_tunnel() {
    let left = Left { created: kani::any(), at: kani::any() };
    let now: u64 = kani::any();
    let expected = if now > left.at && now - left.at > TUNNEL { None } else { Some(left.created) };
    assert_eq!(left.heir(now), expected);
}
